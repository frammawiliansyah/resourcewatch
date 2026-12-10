//! Per-container CPU and memory, read from the cgroup v2 files Docker's
//! systemd driver creates. No access to the Docker socket is needed.
//!
//! Container names are only readable by root, so the `resourcewatch-gpu-clients`
//! helper publishes them; without it containers are listed by short id.

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

const SLICE: &str = "/sys/fs/cgroup/system.slice";
const NAMES_FILE: &str = "/run/resourcewatch-gpu/containers.json";

#[derive(Debug, Clone, Serialize)]
pub struct ContainerInfo {
    pub name: String,
    /// One core = 100%, like the process list.
    pub cpu_pct: f32,
    pub mem_bytes: u64,
}

/// Value of `key` in a "key value" per line cgroup file.
fn stat_value(path: &Path, key: &str) -> Option<u64> {
    fs::read_to_string(path).ok()?.lines().find_map(|line| {
        let (k, v) = line.split_once(' ')?;
        (k == key).then(|| v.parse().ok())?
    })
}

#[derive(Default)]
pub struct ContainerMonitor {
    /// CPU time (microseconds) per container at the previous tick.
    last_usage: HashMap<String, u64>,
}

impl ContainerMonitor {
    pub fn collect(&mut self, elapsed_secs: f64) -> Vec<ContainerInfo> {
        let Ok(entries) = fs::read_dir(SLICE) else {
            return Vec::new();
        };
        let names: HashMap<String, String> = fs::read(NAMES_FILE)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();

        let mut usage = HashMap::new();
        let mut containers = Vec::new();
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let Some(id) = file_name
                .to_str()
                .and_then(|n| n.strip_prefix("docker-")?.strip_suffix(".scope"))
            else {
                continue;
            };
            let dir = entry.path();
            let Some(cpu_usec) = stat_value(&dir.join("cpu.stat"), "usage_usec") else {
                continue;
            };
            let cpu_pct = self.last_usage.get(id).map_or(0.0, |&prev| {
                (cpu_usec.saturating_sub(prev) as f64 / (elapsed_secs.max(0.001) * 10_000.0)) as f32
            });
            // Same figure `docker stats` shows: usage minus reclaimable file cache.
            let current: u64 = fs::read_to_string(dir.join("memory.current"))
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            let cache = stat_value(&dir.join("memory.stat"), "inactive_file").unwrap_or(0);

            usage.insert(id.to_string(), cpu_usec);
            containers.push(ContainerInfo {
                name: names
                    .get(id)
                    .cloned()
                    .unwrap_or_else(|| id.chars().take(12).collect()),
                cpu_pct,
                mem_bytes: current.saturating_sub(cache),
            });
        }
        self.last_usage = usage;
        containers.sort_by_key(|c| std::cmp::Reverse(c.mem_bytes));
        containers
    }
}
