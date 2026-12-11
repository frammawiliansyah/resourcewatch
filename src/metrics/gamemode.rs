//! A switch for the user's `gamemode-on` / `gamemode-off` commands, which stop
//! background containers and services before gaming and bring them back
//! afterwards. Turning it on also sets the fans to 100%, turning it off sets
//! them back to auto. Set up with `deploy/gamemode/install.sh`; without it
//! nothing is shown.
//!
//! The commands run in their own root-owned unit, `rw-gamemode@on|off.service`,
//! so ResourceWatch is never part of what they stop. "On" is read from the
//! state `gamemode-on` leaves behind, so it stays right when the commands are
//! also used from a terminal.

use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;

const CONFIG_FILE: &str = "/etc/resourcewatch/gamemode.json";
/// Written by the unit after each run: "ok" or "error: ...".
const RESULT_FILE: &str = "/run/rw-gamemode.result";

pub const ACTIONS: &[&str] = &["on", "off"];

#[derive(Deserialize)]
struct Config {
    state_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GameModeInfo {
    pub on: bool,
    /// A command is running right now (stopping containers takes a while).
    pub busy: bool,
    /// How many containers `gamemode-on` stopped.
    pub stopped: usize,
    /// How many services (databases, the gateway) it stopped.
    pub services: usize,
    pub error: Option<String>,
}

pub struct GameModeMonitor {
    config: Option<Config>,
}

impl GameModeMonitor {
    pub fn new() -> Self {
        Self {
            config: fs::read(CONFIG_FILE)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok()),
        }
    }

    pub fn collect(&self) -> Option<GameModeInfo> {
        let c = self.config.as_ref()?;
        let containers = fs::read_to_string(format!("{}/containers", c.state_dir)).ok();
        let units = fs::read_to_string(format!("{}/units", c.state_dir)).unwrap_or_default();
        let busy = ACTIONS.iter().any(|a| {
            fs::read_to_string(format!(
                "/sys/fs/cgroup/system.slice/system-rw\\x2dgamemode.slice/rw-gamemode@{a}.service/cgroup.procs"
            ))
            .is_ok_and(|p| !p.trim().is_empty())
        });
        let error = fs::read_to_string(RESULT_FILE)
            .ok()
            .and_then(|r| r.trim().strip_prefix("error: ").map(str::to_string))
            .filter(|_| !busy);
        Some(GameModeInfo {
            on: containers.is_some(),
            busy,
            stopped: containers
                .map(|c| c.lines().filter(|l| !l.trim().is_empty()).count())
                .unwrap_or(0),
            services: units.lines().filter(|l| !l.trim().is_empty()).count(),
            error,
        })
    }
}

/// Starts the root-owned `rw-gamemode@<action>.service` without waiting for it;
/// the polkit rule shipped with it lets this service's user start only those
/// two instances.
pub fn control(action: &str) -> Result<(), String> {
    let unit = format!("rw-gamemode@{action}.service");
    let output = Command::new("systemctl")
        .args(["start", "--no-block", "--no-ask-password", unit.as_str()])
        .output()
        .map_err(|e| format!("failed to run systemctl: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}
