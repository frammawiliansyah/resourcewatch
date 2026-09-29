use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::process::Command;
use std::time::Instant;
use sysinfo::ProcessStatus;

const TOP_N: usize = 8;

/// A process counts as CPU-stuck once it holds at least this much CPU
/// (sysinfo reports one core = 100%, so this is half a core) continuously
/// for STUCK_CPU_DURATION_SECS.
const STUCK_CPU_PCT: f32 = 50.0;
const STUCK_CPU_DURATION_SECS: u64 = 20;
/// A process in Linux "D" state (ProcessStatus::Dead in sysinfo — actually
/// uninterruptible I/O sleep, not a dead process) this long is flagged too;
/// it can't be killed until the I/O it's blocked on resolves, but the user
/// should still see it.
const STUCK_IO_DURATION_SECS: u64 = 15;

#[derive(Debug, Clone, Serialize)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f32,
    pub mem_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StuckProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f32,
    pub mem_bytes: u64,
    pub reason: String,
    pub stuck_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessesInfo {
    pub top_cpu: Vec<ProcessEntry>,
    pub top_mem: Vec<ProcessEntry>,
    pub stuck: Vec<StuckProcessEntry>,
}

/// Remembers, per pid, when it first crossed the high-CPU threshold so a
/// single busy poll doesn't get flagged — only sustained CPU use does.
/// Lives in `Collector` and is threaded through one `tick()` to the next.
#[derive(Default)]
pub struct StuckTracker {
    high_cpu_since: HashMap<u32, Instant>,
}

impl StuckTracker {
    pub fn new() -> Self {
        Self::default()
    }
}

pub fn collect(sys: &sysinfo::System, tracker: &mut StuckTracker) -> ProcessesInfo {
    let mut entries: Vec<ProcessEntry> = sys
        .processes()
        .values()
        .map(|p| ProcessEntry {
            pid: p.pid().as_u32(),
            name: p.name().to_string_lossy().to_string(),
            cpu_pct: p.cpu_usage(),
            mem_bytes: p.memory(),
        })
        .collect();

    let live_pids: HashSet<u32> = sys.processes().keys().map(|p| p.as_u32()).collect();
    tracker.high_cpu_since.retain(|pid, _| live_pids.contains(pid));

    let now = Instant::now();
    let mut stuck = Vec::new();
    for p in sys.processes().values() {
        let pid = p.pid().as_u32();
        let cpu = p.cpu_usage();

        if cpu >= STUCK_CPU_PCT {
            let since = *tracker.high_cpu_since.entry(pid).or_insert(now);
            let secs = now.duration_since(since).as_secs();
            if secs >= STUCK_CPU_DURATION_SECS {
                stuck.push(StuckProcessEntry {
                    pid,
                    name: p.name().to_string_lossy().to_string(),
                    cpu_pct: cpu,
                    mem_bytes: p.memory(),
                    reason: format!("{cpu:.0}% CPU sustained for {secs}s"),
                    stuck_secs: secs,
                });
                continue;
            }
        } else {
            tracker.high_cpu_since.remove(&pid);
        }

        if p.status() == ProcessStatus::Dead {
            let run_secs = p.run_time();
            if run_secs >= STUCK_IO_DURATION_SECS {
                stuck.push(StuckProcessEntry {
                    pid,
                    name: p.name().to_string_lossy().to_string(),
                    cpu_pct: cpu,
                    mem_bytes: p.memory(),
                    reason: "stuck in uninterruptible I/O wait".to_string(),
                    stuck_secs: run_secs,
                });
            }
        }
    }
    stuck.sort_by(|a, b| b.stuck_secs.cmp(&a.stuck_secs));

    entries.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct));
    let top_cpu = entries.iter().take(TOP_N).cloned().collect();

    entries.sort_by_key(|e| std::cmp::Reverse(e.mem_bytes));
    let top_mem = entries.into_iter().take(TOP_N).collect();

    ProcessesInfo {
        top_cpu,
        top_mem,
        stuck,
    }
}

/// Asks the root-owned `kill-process@<pid>.service` (installed by
/// `deploy/kill-process/install.sh`) to terminate `pid`. ResourceWatch runs
/// as its own unprivileged user and can't signal processes owned by the
/// desktop user directly, so this goes through the same
/// systemd-template-unit + polkit-rule bridge as fan mode switching
/// (see `fans::set_mode`). The helper script itself re-checks process
/// ownership and a deny-list before signaling anything.
pub fn kill(pid: u32) -> Result<(), String> {
    let unit = format!("kill-process@{pid}.service");
    let output = Command::new("systemctl")
        .args(["start", "--no-ask-password", unit.as_str()])
        .output()
        .map_err(|e| format!("failed to run systemctl: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}
