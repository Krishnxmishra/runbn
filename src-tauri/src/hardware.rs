use crate::platform;
use serde::Serialize;
use std::path::Path;
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Gpu {
    pub name: String,
    /// Memory that belongs to the GPU alone.
    pub vram: u64,
    /// System memory the GPU may borrow.
    pub shared: u64,
    /// Integrated graphics, which use system memory.
    pub unified: bool,
    /// Whether the engine can use this GPU.
    pub accelerated: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub os: String,
    pub cpu: String,
    pub cores: usize,
    pub avx2: bool,
    pub ram_total: u64,
    pub ram_available: u64,
    pub gpus: Vec<Gpu>,
    pub disk_free: u64,
    pub disk_total: u64,
}

impl Hardware {
    /// The GPU the engine will do best on: dedicated first, then the one with most memory.
    pub fn best_gpu(&self) -> Option<&Gpu> {
        self.gpus
            .iter()
            .filter(|g| g.accelerated)
            .max_by_key(|g| (!g.unified, g.vram))
    }
}

pub fn detect(data_dir: &Path) -> Hardware {
    let system = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    );
    let (disk_free, disk_total) = disk_space(data_dir);
    Hardware {
        os: System::long_os_version().unwrap_or_else(|| "Unknown".into()),
        cpu: system
            .cpus()
            .first()
            .map(|c| tidy(c.brand()))
            .unwrap_or_else(|| "Unknown processor".into()),
        cores: System::physical_core_count().unwrap_or(1),
        avx2: has_avx2(),
        ram_total: system.total_memory(),
        ram_available: system.available_memory(),
        gpus: platform::detect_gpus()
            .into_iter()
            .map(|g| Gpu {
                name: tidy(&g.name),
                ..g
            })
            .collect(),
        disk_free,
        disk_total,
    }
}

/// Free and total bytes on the drive that holds `path`.
pub fn disk_space(path: &Path) -> (u64, u64) {
    let disks = Disks::new_with_refreshed_list();
    disks
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| (d.available_space(), d.total_space()))
        .unwrap_or((0, 0))
}

fn tidy(name: &str) -> String {
    let name = name
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("(tm)", "");
    name.split(" @ ")
        .next()
        .unwrap_or(&name)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    true
}
