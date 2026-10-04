use serde::{Deserialize, Serialize};
use sysinfo::System;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Gpu {
    pub name: String,
    pub vendor: String,
    pub total_gib: f64,
    pub available_gib: f64,
    pub estimated: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Hardware {
    pub cpu: String,
    pub cores: usize,
    #[serde(default)]
    pub threads: usize,
    pub ram_gib: f64,
    pub available_ram_gib: f64,
    pub gpus: Vec<Gpu>,
}
pub fn detect() -> Hardware {
    let mut system = System::new_all();
    system.refresh_memory();
    let mut h = Hardware {
        cpu: system
            .cpus()
            .first()
            .map(|c| c.brand().into())
            .unwrap_or_default(),
        cores: System::physical_core_count().unwrap_or(1),
        threads: system.cpus().len(),
        ram_gib: system.total_memory() as f64 / 1073741824.,
        available_ram_gib: system.available_memory() as f64 / 1073741824.,
        gpus: vec![],
    };
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Graphics::Dxgi::*;
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            for index in 0..32 {
                let Ok(adapter) = factory.EnumAdapters1(index) else {
                    break;
                };
                if let Ok(desc) = adapter.GetDesc1() {
                    if desc.Flags & 2 != 0 || desc.DedicatedVideoMemory < 100_000_000 {
                        continue;
                    }
                    let len = desc
                        .Description
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(desc.Description.len());
                    let total = desc.DedicatedVideoMemory as f64 / 1073741824.;
                    h.gpus.push(Gpu {
                        name: String::from_utf16_lossy(&desc.Description[..len]),
                        vendor: match desc.VendorId {
                            0x10de => "NVIDIA",
                            0x1002 => "AMD",
                            0x8086 => "Intel",
                            _ => "Other",
                        }
                        .into(),
                        total_gib: total,
                        available_gib: (total - 1.5).max(0.),
                        estimated: true,
                    });
                }
            }
        }
    }
    if h.gpus.iter().any(|g| g.vendor == "NVIDIA")
        && let Ok(text) = crate::platform::run(
            std::path::Path::new("nvidia-smi.exe"),
            &[
                "--query-gpu=memory.total,memory.free",
                "--format=csv,noheader,nounits",
            ],
            std::time::Duration::from_secs(4),
        )
    {
        for (gpu, line) in h
            .gpus
            .iter_mut()
            .filter(|g| g.vendor == "NVIDIA")
            .zip(text.lines())
        {
            let n: Vec<f64> = line
                .split(',')
                .filter_map(|s| s.trim().parse().ok())
                .collect();
            if n.len() == 2 {
                gpu.total_gib = n[0] / 1024.;
                gpu.available_gib = n[1] / 1024.;
                gpu.estimated = false;
            }
        }
    }
    h
}
