//! What this computer has, for a rough guess of what it can do.

use serde::Serialize;
use sysinfo::{CpuRefreshKind, Gpus, MemoryRefreshKind, RefreshKind, System};

#[derive(Debug, Serialize)]
pub struct Hardware {
    pub cpu: String,
    /// In bytes.
    pub ram: u64,
    /// Memory of the largest graphics card, in bytes. 0 if there is none or nobody can tell.
    pub vram: u64,
    /// Graphics and processor share the memory, as in Macs with Apple Silicon.
    pub unified: bool,
}

pub fn look() -> Hardware {
    let what = RefreshKind::nothing()
        .with_memory(MemoryRefreshKind::nothing().with_ram())
        .with_cpu(CpuRefreshKind::nothing());
    let system = System::new_with_specifics(what).ok();
    let unified = cfg!(all(target_os = "macos", target_arch = "aarch64"));
    let gpus = if unified { None } else { Gpus::new_with_refreshed_list().ok() };
    Hardware {
        cpu: system.iter().flat_map(|s| s.cpus()).next().map(|c| c.brand().trim().to_owned()).unwrap_or_default(),
        ram: system.as_ref().map_or(0, |s| s.total_memory()),
        vram: gpus.iter().flat_map(|g| g.iter()).filter_map(|g| g.total_memory()).max().unwrap_or(0),
        unified,
    }
}

/// Real cores: Whisper gains nothing from the virtual ones.
pub fn cores() -> usize {
    let all = |_| std::thread::available_parallelism().map_or(4, |n| n.get());
    System::physical_core_count().unwrap_or_else(all).clamp(1, 16)
}
