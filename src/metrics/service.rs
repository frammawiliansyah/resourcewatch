//! One user service (for example a local LLM server) that can be started and
//! stopped from the dashboard. Set up with `deploy/user-service/install.sh`;
//! without it nothing is shown.

use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;

const CONFIG_FILE: &str = "/etc/resourcewatch/service.json";

pub const ACTIONS: &[&str] = &["start", "stop"];

#[derive(Deserialize)]
struct Config {
    label: String,
    unit: String,
    uid: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServiceInfo {
    pub label: String,
    pub unit: String,
    pub running: bool,
    pub mem_bytes: u64,
}

pub struct ServiceMonitor {
    config: Option<Config>,
}

impl ServiceMonitor {
    pub fn new() -> Self {
        Self {
            config: fs::read(CONFIG_FILE)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok()),
        }
    }

    /// A unit has processes in its cgroup exactly while it is running.
    pub fn collect(&self) -> Option<ServiceInfo> {
        let c = self.config.as_ref()?;
        let cgroup = format!(
            "/sys/fs/cgroup/user.slice/user-{0}.slice/user@{0}.service/app.slice/{1}",
            c.uid, c.unit
        );
        let running = fs::read_to_string(format!("{cgroup}/cgroup.procs"))
            .is_ok_and(|procs| !procs.trim().is_empty());
        let mem_bytes = fs::read_to_string(format!("{cgroup}/memory.current"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
        Some(ServiceInfo {
            label: c.label.clone(),
            unit: c.unit.clone(),
            running,
            mem_bytes,
        })
    }
}

/// Starts the root-owned `rw-service@<action>.service`; the polkit rule shipped
/// with it lets this service's user start only those two instances.
pub fn control(action: &str) -> Result<(), String> {
    let unit = format!("rw-service@{action}.service");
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
