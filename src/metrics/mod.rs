pub mod containers;
pub mod cpu;
pub mod diskio;
pub mod fans;
pub mod gamemode;
pub mod gpu;
pub mod intel_gpu;
pub mod network;
pub mod processes;
pub mod ram;
pub mod service;
pub mod storage;
pub mod temperature;

use serde::Serialize;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use sysinfo::{
    Components, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind,
};

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub ts: u64,
    pub cpu: cpu::CpuInfo,
    pub ram: ram::RamInfo,
    pub gpu: gpu::GpuInfo,
    pub intel_gpu: intel_gpu::IntelGpuInfo,
    pub storage: storage::StorageInfo,
    pub network: network::NetworkInfo,
    pub disk_io: diskio::DiskIoInfo,
    pub fans: fans::FanInfo,
    pub processes: processes::ProcessesInfo,
    pub containers: Vec<containers::ContainerInfo>,
    pub service: Option<service::ServiceInfo>,
    pub gamemode: Option<gamemode::GameModeInfo>,
}

pub struct Collector {
    sys: System,
    disks: Disks,
    networks: Networks,
    components: Components,
    gpu: gpu::GpuMonitor,
    fans: fans::FanMonitor,
    stuck_processes: processes::StuckTracker,
    containers: containers::ContainerMonitor,
    service: service::ServiceMonitor,
    gamemode: gamemode::GameModeMonitor,
    last_tick: Instant,
}

impl Collector {
    pub fn new() -> Self {
        Self {
            sys: System::new(),
            disks: Disks::new_with_refreshed_list(),
            networks: Networks::new_with_refreshed_list(),
            components: Components::new_with_refreshed_list(),
            gpu: gpu::GpuMonitor::new(),
            fans: fans::FanMonitor::new(),
            stuck_processes: processes::StuckTracker::new(),
            containers: containers::ContainerMonitor::default(),
            service: service::ServiceMonitor::new(),
            gamemode: gamemode::GameModeMonitor::new(),
            last_tick: Instant::now(),
        }
    }

    pub fn tick(&mut self) -> Snapshot {
        let elapsed_secs = self.last_tick.elapsed().as_secs_f64();
        self.last_tick = Instant::now();

        // Only what the snapshot uses. Threads are skipped: listing them as
        // processes is expensive and fills the top lists with duplicates.
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet)
                .without_tasks(),
        );
        self.disks.refresh(false);
        self.networks.refresh(false);
        self.components.refresh(false);

        let temp_c = temperature::cpu_temp(&self.components);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        Snapshot {
            ts,
            cpu: cpu::collect(&self.sys, temp_c),
            ram: ram::collect(&self.sys),
            gpu: self.gpu.collect(&self.sys),
            intel_gpu: intel_gpu::collect(),
            storage: storage::collect(&self.disks),
            network: network::collect(&self.networks, elapsed_secs),
            disk_io: diskio::collect(&self.disks, elapsed_secs),
            fans: self.fans.collect(),
            processes: processes::collect(&self.sys, &mut self.stuck_processes),
            containers: self.containers.collect(elapsed_secs),
            service: self.service.collect(),
            gamemode: self.gamemode.collect(),
        }
    }
}
