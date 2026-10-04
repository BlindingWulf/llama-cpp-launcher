use crate::{
    arguments::{effective_cache, mtp_active},
    config::Profile,
    gguf::ModelInfo,
    hardware::Hardware,
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Admission {
    Allow,
    Warn,
    Confirm,
    Block,
}
#[derive(Clone, Debug)]
pub struct Policy {
    pub vram: f64,
    pub ram: f64,
    pub tight_vram: f64,
    pub tight_ram: f64,
    pub action: Admission,
}
pub fn policy(p: &Profile) -> Policy {
    let (vram, ram, tight_vram, tight_ram, action) = match p.memory_safety.as_str() {
        "Relaxed" => (0.5, 1.5, 1., 2., Admission::Confirm),
        "Strict" => (2., 6., 3., 6., Admission::Block),
        "Off" => (0., 0., 0., 0., Admission::Allow),
        "Custom" => (
            p.custom_vram_reserve_gi_b,
            p.custom_ram_reserve_gi_b,
            2.,
            4.,
            match p.custom_over_budget_action.as_str() {
                "Block" => Admission::Block,
                "Warn" => Admission::Warn,
                _ => Admission::Confirm,
            },
        ),
        _ => (1., 3., 2., 4., Admission::Confirm),
    };
    Policy {
        vram,
        ram,
        tight_vram,
        tight_ram,
        action,
    }
}
#[derive(Clone, Debug)]
pub struct Estimate {
    pub vram: f64,
    pub ram: f64,
    pub headroom: f64,
    pub recommended: i64,
    pub state: String,
    pub approximate: bool,
    pub over: bool,
    pub admission: Admission,
}
pub fn factor(cache: &str) -> f64 {
    match cache.to_uppercase().as_str() {
        "F32" => 4.,
        "F16" | "BF16" => 2.,
        "Q8_0" => 1.0625,
        "Q5_1" => 0.75,
        "Q5_0" => 0.6875,
        "Q4_1" => 0.625,
        "TURBO4" => 66. / 128.,
        "TURBO3" => 50. / 128.,
        _ => 0.5625,
    }
}
pub fn calculate(m: &ModelInfo, p: &Profile, h: &Hardware, backend: &str) -> Estimate {
    let policy = policy(p);
    let g = h.gpus.first();
    let gpu = backend != "CPU" && g.is_some() && p.text("GpuLayers") != "0";
    let layers = m.layers.max(1) as f64;
    let fraction = if !gpu {
        0.
    } else if p.text("GpuLayers").eq_ignore_ascii_case("ALL") {
        1.
    } else {
        (p.int("GpuLayers") as f64 / layers).clamp(0., 1.)
    };
    let attn = if m.full_attention_interval > 0 {
        (layers / m.full_attention_interval as f64).ceil()
    } else {
        layers
    };
    let uncertain = m.kv_heads == 0 || m.key_length == 0 || m.value_length == 0;
    let (k, v) = effective_cache(p, m);
    let per = if uncertain {
        0.0005
    } else {
        attn * m.kv_heads as f64
            * (m.key_length as f64 * factor(&k) + m.value_length as f64 * factor(&v))
            / 1073741824.
    };
    let mut buffers =
        1.25 + p.int("UBatchSize") as f64 / 2048. + if mtp_active(p, m) { 1. } else { 0.2 };
    if let Ok(f) = std::fs::metadata(p.text("Mmproj")) {
        buffers += f.len() as f64 / 1073741824.;
    }
    let weights = m.gib() * 1.05;
    let kv = p.int("ContextSize") as f64 * per;
    let cpu_moe = gpu && p.boolean("CpuMoe");
    let cpu_layers = (p.int("CpuMoeLayers") as f64).clamp(0., layers);
    let measured = cpu_moe && m.validated_flash_next() && cpu_layers > 0. && cpu_layers < layers;
    let future =
        (m.has_ple || m.architecture.eq_ignore_ascii_case("qwen4exp")) && !m.validated_flash_next();
    let gw = if measured {
        weights * (0.043 + 0.0135 * (layers - cpu_layers))
    } else if cpu_moe && !future {
        weights * fraction * 0.06
    } else {
        weights * fraction
    };
    let rw = if cpu_moe && future {
        weights
    } else if cpu_moe {
        weights * (1. - fraction + 0.30 * fraction)
    } else {
        weights * (1. - fraction)
    };
    let vram = if gpu {
        gw + kv * fraction
            + buffers
            + if measured && mtp_active(p, m) {
                2.2
            } else {
                0.
            }
    } else {
        0.
    };
    let ram = if measured && p.int("WorkingSetLimitGiB") > 0 {
        p.int("WorkingSetLimitGiB") as f64
    } else {
        rw + buffers
            + kv * (1. - fraction)
            + weights.min(2.)
            + p.int("PromptCacheMiB") as f64 / 1024.
    };
    let vb = if gpu {
        (g.unwrap().available_gib - policy.vram).max(0.)
    } else {
        0.
    };
    let rb = (h.available_ram_gib - policy.ram).max(0.);
    let vl = if fraction > 0. {
        (vb - gw - buffers) / per / fraction
    } else {
        f64::INFINITY
    };
    let rl = if fraction < 1. {
        (rb - rw - buffers - weights.min(2.) - p.int("PromptCacheMiB") as f64 / 1024.)
            / per
            / (1. - fraction)
    } else {
        f64::INFINITY
    };
    let native = (if m.native_context > 0 {
        m.native_context
    } else {
        32768
    })
    .clamp(256, 1048576) as f64;
    let recommended = ((vl.min(rl).min(native) / 256.).floor() * 256.).clamp(256., native) as i64;
    let vm = if gpu { vb - vram } else { f64::INFINITY };
    let rm = rb - ram;
    let over = vm < 0. || rm < 0.;
    let approximate =
        uncertain || cpu_moe || m.has_ple || m.hybrid() || g.is_some_and(|g| gpu && g.estimated);
    let state = if over {
        "Likely to exceed memory"
    } else if approximate {
        "Estimate uncertain"
    } else if vm < policy.tight_vram || rm < policy.tight_ram {
        "Tight"
    } else {
        "Comfortable"
    };
    let admission = if p.memory_safety == "Off" {
        Admission::Allow
    } else if over {
        policy.action
    } else if state != "Comfortable" {
        Admission::Warn
    } else {
        Admission::Allow
    };
    Estimate {
        vram,
        ram,
        headroom: vm.min(rm),
        recommended,
        state: state.into(),
        approximate,
        over,
        admission,
    }
}
pub fn optimize(p: &mut Profile, m: &ModelInfo, h: &Hardware, backend: &str) -> bool {
    if (m.has_ple || m.architecture.eq_ignore_ascii_case("qwen4exp")) && !m.validated_flash_next() {
        return false;
    }
    p.set_cache("CacheK", "Q8_0");
    p.set_cache("CacheV", "Q8_0");
    p.set("Threads", h.cores as i64);
    p.set("ThreadsBatch", h.cores as i64);
    let flash = m.validated_flash_next();
    let g = h.gpus.first().filter(|_| backend != "CPU");
    let roomy = backend == "CUDA"
        && g.is_some_and(|g| g.available_gib >= 24. && m.gib() * 1.05 + 6. <= g.available_gib);
    let moderate = g.is_some_and(|g| m.gib() * 1.05 + 4. <= g.available_gib);
    p.set(
        "BatchSize",
        if flash {
            512
        } else if roomy {
            4096
        } else if moderate {
            2048
        } else {
            512
        },
    );
    p.set(
        "UBatchSize",
        if flash {
            512
        } else if roomy {
            1024
        } else if moderate {
            512
        } else {
            128
        },
    );
    let cpu_moe = flash && g.is_some_and(|g| m.gib() > g.available_gib * 2.);
    p.set("CpuMoe", cpu_moe);
    if cpu_moe {
        p.set("CpuMoeLayers", 36);
        p.set("WorkingSetLimitGiB", 65);
        p.set("PromptCacheMiB", 2048);
        p.set("MoeCacheEnabled", false);
    }
    let layers = m.layers.max(1) as f64;
    let fit = g
        .map(|g| {
            ((g.available_gib - 3.) / (m.gib().max(0.1) * 1.05) * layers)
                .floor()
                .clamp(0., layers) as i64
        })
        .unwrap_or(0);
    p.set(
        "GpuLayers",
        if cpu_moe || fit == layers as i64 {
            "ALL".into()
        } else {
            fit.to_string()
        },
    );
    p.set(
        "ContextSize",
        calculate(m, p, h, backend)
            .recommended
            .min(if flash { 65536 } else { 32768 }),
    );
    p.set("FlashAttention", true);
    true
}
