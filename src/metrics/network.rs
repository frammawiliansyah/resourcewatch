use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct InterfaceInfo {
    pub name: String,
    pub rx_bytes_per_sec: u64,
    pub tx_bytes_per_sec: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetworkInfo {
    pub rx_bytes_per_sec: u64,
    pub tx_bytes_per_sec: u64,
    pub interfaces: Vec<InterfaceInfo>,
}

/// Container plumbing: its traffic is either local or already counted on the
/// physical interface it leaves through.
fn is_container_iface(name: &str) -> bool {
    name == "lo"
        || ["veth", "br-", "docker"]
            .iter()
            .any(|p| name.starts_with(p))
}

/// Hardware NICs have a `device` link in sysfs; tunnels such as WireGuard
/// don't. Without sysfs (macOS) every interface counts.
fn is_physical(name: &str) -> bool {
    let sysfs = Path::new("/sys/class/net");
    !sysfs.exists() || sysfs.join(name).join("device").exists()
}

/// The totals cover physical interfaces only, so VPN traffic isn't counted twice.
///
/// `networks` must already have been refreshed for this tick; `received()`/
/// `transmitted()` report bytes since the previous refresh, so we divide by
/// the actually-elapsed time to get an accurate rate even if the tick loop
/// jitters relative to the configured interval.
pub fn collect(networks: &sysinfo::Networks, elapsed_secs: f64) -> NetworkInfo {
    let elapsed_secs = elapsed_secs.max(0.001);
    let mut total_rx = 0u64;
    let mut total_tx = 0u64;
    let interfaces = networks
        .list()
        .iter()
        .filter(|(name, _)| !is_container_iface(name))
        .map(|(name, data)| {
            let rx = (data.received() as f64 / elapsed_secs) as u64;
            let tx = (data.transmitted() as f64 / elapsed_secs) as u64;
            if is_physical(name) {
                total_rx += rx;
                total_tx += tx;
            }
            InterfaceInfo {
                name: name.clone(),
                rx_bytes_per_sec: rx,
                tx_bytes_per_sec: tx,
            }
        })
        .collect();
    NetworkInfo {
        rx_bytes_per_sec: total_rx,
        tx_bytes_per_sec: total_tx,
        interfaces,
    }
}
