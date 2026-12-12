use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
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
    /// The program, or for an interpreter the script it runs, as written on the command line.
    pub path: Option<String>,
    /// The systemd service or scope the process belongs to.
    pub unit: Option<String>,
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

/// Interpreters whose own name says nothing about what is running.
const INTERPRETERS: &[&str] = &["node", "python", "python3", "bun", "deno", "ruby", "java"];
/// File and folder names too common to identify a program.
const VAGUE: &[&str] = &[
    "index", "main", "server", "cli", "app", "worker", "__main__", "dist", "build", "bin", "src",
    "lib", ".bin",
];

/// "node openclaw" instead of "MainThread", "python delegate-mcp" instead of
/// "python". Only script paths and `-m` modules are taken from the command
/// line, so other arguments (which may hold secrets) are never shown.
pub fn display_name(p: &sysinfo::Process) -> String {
    let args: Vec<String> = p
        .cmd()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    describe(&p.name().to_string_lossy(), &args)
}

/// What an interpreter was asked to run.
enum Target<'a> {
    Module(&'a str),
    Script(&'a str),
}

fn interpreter(args: &[String]) -> Option<&str> {
    let program = args
        .first()
        .and_then(|a| Path::new(a).file_name()?.to_str())?;
    INTERPRETERS
        .iter()
        .any(|i| program.starts_with(i))
        .then_some(program)
}

/// The `-m` module or script path among the arguments of an interpreter; nothing else is looked at.
fn target(args: &[String]) -> Option<Target<'_>> {
    let mut rest = args.iter().skip(1);
    while let Some(arg) = rest.next() {
        if arg == "-m"
            && let Some(module) = rest.next()
        {
            return Some(Target::Module(module));
        }
        if arg == "-c" || arg == "-e" {
            break;
        }
        let looks_like_script = !arg.starts_with('-')
            && !arg.contains(['=', '@', ' '])
            && !arg.contains("://")
            && (arg.contains('/')
                || [".js", ".mjs", ".py", ".rb", ".jar"]
                    .iter()
                    .any(|ext| arg.ends_with(ext)));
        if looks_like_script {
            return Some(Target::Script(arg));
        }
    }
    None
}

fn describe(name: &str, args: &[String]) -> String {
    let Some(program) = interpreter(args) else {
        return name.to_string();
    };
    match target(args) {
        Some(Target::Module(module)) => format!("{program} {module}"),
        Some(Target::Script(script)) => format!("{program} {}", script_label(Path::new(script))),
        None => program.to_string(),
    }
}

/// The first word of a command line when it is an absolute path. Some programs (Chrome) rewrite
/// their command line into one string, so the first argument holds every argument: only the
/// part before the first space is kept.
fn first_path(arg: &str) -> Option<String> {
    let word = arg.split(' ').next()?;
    (word.starts_with('/') && !word.contains('=')).then(|| word.to_string())
}

/// Where the program lives: the script of an interpreter (or the interpreter itself when it has
/// no script, such as `python -c`), otherwise the first word of the command line when it is an
/// absolute path. Nothing else of the command line is returned.
fn command_path(args: &[String]) -> Option<String> {
    let first = args.first()?;
    if interpreter(args).is_some()
        && let Some(Target::Script(script)) = target(args)
    {
        return Some(script.to_string());
    }
    first_path(first)
}

/// The last service or scope in a cgroup line such as
/// `0::/system.slice/paranje-v2-api.service`.
fn unit_of(cgroup: &str) -> Option<String> {
    cgroup
        .lines()
        .filter_map(|l| l.rsplit(':').next())
        .flat_map(|path| path.rsplit('/'))
        .find(|part| part.ends_with(".service") || part.ends_with(".scope"))
        .filter(|unit| *unit != "init.scope")
        .map(tidy_unit)
}

/// systemd escapes `-` as `\x2d` in unit names, and a container is only a hash.
fn tidy_unit(unit: &str) -> String {
    let unit = unit.replace("\\x2d", "-");
    match unit
        .strip_prefix("docker-")
        .and_then(|h| h.strip_suffix(".scope"))
    {
        Some(hash) if hash.len() >= 12 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => {
            format!("docker container {}", &hash[..12])
        }
        _ => unit,
    }
}

/// The file name, or for something like `openclaw/dist/index.js` the nearest
/// folder that actually names the program.
fn script_label(path: &Path) -> String {
    let file = path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default();
    let stem = path.file_stem().and_then(|f| f.to_str()).unwrap_or(file);
    if !VAGUE.contains(&stem) {
        return file.to_string();
    }
    path.ancestors()
        .skip(1)
        .filter_map(|a| a.file_name()?.to_str())
        .find(|part| !VAGUE.contains(part) && !part.starts_with('.'))
        .unwrap_or(file)
        .to_string()
}

pub fn collect(sys: &sysinfo::System, tracker: &mut StuckTracker) -> ProcessesInfo {
    let mut entries: Vec<ProcessEntry> = sys
        .processes()
        .values()
        .map(|p| ProcessEntry {
            pid: p.pid().as_u32(),
            name: display_name(p),
            cpu_pct: p.cpu_usage(),
            mem_bytes: p.memory(),
            path: None,
            unit: None,
        })
        .collect();

    let live_pids: HashSet<u32> = sys.processes().keys().map(|p| p.as_u32()).collect();
    tracker
        .high_cpu_since
        .retain(|pid, _| live_pids.contains(pid));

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
                    name: display_name(p),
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
                    name: display_name(p),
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
    let mut top_cpu: Vec<ProcessEntry> = entries.iter().take(TOP_N).cloned().collect();

    entries.sort_by_key(|e| std::cmp::Reverse(e.mem_bytes));
    let mut top_mem: Vec<ProcessEntry> = entries.into_iter().take(TOP_N).collect();

    // Only the rows that are shown: the cgroup is a file read per process.
    for e in top_cpu.iter_mut().chain(top_mem.iter_mut()) {
        let Some(p) = sys.process(sysinfo::Pid::from_u32(e.pid)) else {
            continue;
        };
        let args: Vec<String> = p
            .cmd()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        // The program file the kernel runs when the command line does not name it (`claude`).
        e.path = command_path(&args).or_else(|| {
            p.exe()
                .map(|x| x.to_string_lossy().into_owned())
                .filter(|x| x.starts_with('/'))
        });
        e.unit = std::fs::read_to_string(format!("/proc/{}/cgroup", e.pid))
            .ok()
            .and_then(|c| unit_of(&c));
    }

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

#[cfg(test)]
mod tests {
    use super::{command_path, describe, unit_of};

    fn run(name: &str, cmd: &str) -> String {
        let args: Vec<String> = cmd.split(' ').map(String::from).collect();
        describe(name, &args)
    }

    #[test]
    fn names_the_script_behind_an_interpreter() {
        assert_eq!(
            run(
                "MainThread",
                "/usr/bin/node --max-old-space-size=1 /usr/lib/node_modules/openclaw/dist/index.js gateway"
            ),
            "node openclaw"
        );
        assert_eq!(
            run("python", "/x/.venv/bin/python server.py"),
            "python server.py"
        );
        assert_eq!(
            run("python", "/v/bin/python /l/delegate-mcp/server.py"),
            "python delegate-mcp"
        );
        assert_eq!(
            run("python3", "python3 -m http.server"),
            "python3 http.server"
        );
        assert_eq!(
            run("chrome", "/opt/google/chrome --type=renderer"),
            "chrome"
        );
    }

    #[test]
    fn never_shows_other_arguments() {
        assert_eq!(
            run("node", "node --token abc123 --db postgres://u:p@h/db"),
            "node"
        );
        assert_eq!(run("python", "python -c secret/value"), "python");
    }

    fn words(cmd: &str) -> Vec<String> {
        cmd.split(' ').map(String::from).collect()
    }

    #[test]
    fn path_is_the_script_or_the_program() {
        assert_eq!(
            command_path(&words("/usr/bin/node /home/u/app/mcp/server.js --token abc")),
            Some("/home/u/app/mcp/server.js".to_string())
        );
        assert_eq!(
            command_path(&words("/opt/paranje-backend-v2/bin/api")),
            Some("/opt/paranje-backend-v2/bin/api".to_string())
        );
        assert_eq!(command_path(&words("python3 -m http.server")), None);
        // Chrome puts its whole command line in one argument.
        assert_eq!(
            command_path(&["/opt/google/chrome/chrome --type=renderer --x=1".to_string()]),
            Some("/opt/google/chrome/chrome".to_string())
        );
        // An interpreter with inline code: the interpreter, never the code.
        assert_eq!(
            command_path(&words("/opt/h/.venv/bin/python -P -c import_secret")),
            Some("/opt/h/.venv/bin/python".to_string())
        );
        assert_eq!(command_path(&words("postgres: 15/main: checkpointer")), None);
        assert_eq!(command_path(&words("node --db postgres://u:p@h/db")), None);
    }

    #[test]
    fn unit_comes_from_the_cgroup() {
        assert_eq!(
            unit_of("0::/system.slice/paranje-v2-api.service\n"),
            Some("paranje-v2-api.service".to_string())
        );
        assert_eq!(
            unit_of("0::/user.slice/user-1000.slice/user@1000.service/app.slice/app-x.scope\n"),
            Some("app-x.scope".to_string())
        );
        assert_eq!(
            unit_of("0::/system.slice/docker-a612eca0b2a13b777caa710a12f694bd40f267a7068643f9ba01863644229690.scope\n"),
            Some("docker container a612eca0b2a1".to_string())
        );
        assert_eq!(
            unit_of("0::/user.slice/app.slice/app-gnome-google\\x2dchrome-1.scope\n"),
            Some("app-gnome-google-chrome-1.scope".to_string())
        );
        assert_eq!(unit_of("0::/init.scope\n"), None);
        assert_eq!(unit_of("0::/\n"), None);
    }
}
