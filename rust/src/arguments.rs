use crate::{
    config::{Profile, Settings},
    gguf::ModelInfo,
};
use anyhow::{Result, bail, ensure};
use std::path::Path;

pub struct Capabilities {
    blocks: Vec<String>,
}
impl Capabilities {
    pub fn new(help: &str) -> Self {
        let mut blocks: Vec<String> = Vec::new();
        for line in help.lines() {
            if line.trim_start().starts_with('-') {
                blocks.push(line.to_string());
            } else if let Some(last) = blocks.last_mut() {
                last.push('\n');
                last.push_str(line);
            }
        }
        Self { blocks }
    }
    fn option(&self, flag: &str) -> Option<&str> {
        self.blocks
            .iter()
            .find(|block| {
                let first = block.lines().next().unwrap_or("");
                let signature = first
                    .split_whitespace()
                    .take_while(|s| s.starts_with('-') || *s == ",")
                    .collect::<Vec<_>>()
                    .join(" ");
                signature.split([' ', ',']).any(|s| s == flag)
            })
            .map(String::as_str)
    }
    pub fn flag(&self, flag: &str) -> bool {
        self.option(flag)
            .is_some_and(|b| !b.to_ascii_lowercase().contains("argument has been removed"))
    }
    pub fn spec(&self, mode: &str) -> bool {
        if !self.flag("--spec-type") {
            return false;
        }
        let first = self
            .option("--spec-type")
            .unwrap()
            .lines()
            .next()
            .unwrap_or("");
        first
            .split("--spec-type")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .is_some_and(|s| s.split([',', '|', '[', ']']).any(|v| v == mode))
    }
    pub fn required(&self, aliases: &[&str]) -> Result<String> {
        aliases
            .iter()
            .find(|a| self.flag(a))
            .map(|a| (*a).into())
            .ok_or_else(|| {
                anyhow::anyhow!("Selected runtime does not support {}", aliases.join(" or "))
            })
    }
}
pub fn effective_cache(profile: &Profile, model: &ModelInfo) -> (String, String) {
    if !profile.turbo_quant_enabled {
        return (profile.text("CacheK"), profile.text("CacheV"));
    }
    match profile.turbo_quant_preset.as_str() {
        "Balanced" => ("Turbo4".into(), "Turbo4".into()),
        "Memory saver" => (
            if model.architecture.eq_ignore_ascii_case("qwen4exp") {
                "Q8_0"
            } else {
                "Turbo4"
            }
            .into(),
            "Turbo3".into(),
        ),
        "Custom" => (profile.turbo_quant_k.clone(), profile.turbo_quant_v.clone()),
        _ => ("Q8_0".into(), "Turbo4".into()),
    }
}
pub fn mtp_active(profile: &Profile, model: &ModelInfo) -> bool {
    match profile.acceleration.as_str() {
        "On" | "Force MTP (Experimental)" => true,
        "Auto" => {
            model.mtp == "Supported"
                || (!profile.draft_model.is_empty() && Path::new(&profile.draft_model).is_file())
        }
        _ => false,
    }
}
fn add(args: &mut Vec<String>, flag: &str, value: impl ToString) {
    args.push(flag.into());
    args.push(value.to_string());
}
fn single(args: &mut Vec<String>, flag: &str) {
    args.push(flag.into());
}
pub fn build(
    profile: &Profile,
    settings: &Settings,
    model: &ModelInfo,
    backend: &str,
    help: &str,
) -> Result<Vec<String>> {
    let c = Capabilities::new(help);
    let mut a = Vec::new();
    let p = profile;
    let ctx = p.int("ContextSize");
    ensure!(
        (256..=1_048_576).contains(&ctx),
        "Context must be 256–1,048,576 tokens"
    );
    ensure!(
        p.int("UBatchSize") > 0 && p.int("BatchSize") >= p.int("UBatchSize"),
        "UBatch must be positive and not exceed Batch"
    );
    ensure!(
        p.int("Threads") > 0 && p.int("ThreadsBatch") > 0,
        "Thread counts must be positive"
    );
    ensure!(
        (1..=64).contains(&p.int("ParallelSlots")),
        "Parallel slots must be 1–64"
    );
    ensure!(
        (1..=64).contains(&p.int("MtpDraftMax")),
        "Draft maximum must be 1–64"
    );
    for (key, min, max) in [
        ("Temperature", 0.0, 100.0),
        ("TopP", 0.0, 1.0),
        ("MinP", 0.0, 1.0),
        ("PresencePenalty", -100.0, 100.0),
        ("RepeatPenalty", 0.0, 100.0),
        ("MtpDraftPMin", 0.0, 1.0),
    ] {
        let value = p.number(key);
        ensure!(
            value.is_finite() && value >= min && value <= max,
            "Invalid {key}"
        );
    }
    ensure!(p.int("TopK") >= 0, "Top K must be nonnegative");
    if !p.turbo_quant_enabled {
        ensure!(
            crate::config::CACHE_TYPES.contains(&p.text("CacheK").as_str())
                && crate::config::CACHE_TYPES.contains(&p.text("CacheV").as_str()),
            "Invalid K/V cache type"
        );
    }
    ensure!(settings.port > 0, "Invalid server port");
    ensure!(
        !settings.lan || !settings.api_key.trim().is_empty(),
        "LAN requires an API key"
    );
    let layers = p.text("GpuLayers");
    ensure!(
        layers.eq_ignore_ascii_case("ALL") || layers.parse::<u32>().is_ok(),
        "GPU layers must be ALL or a nonnegative integer"
    );
    add(&mut a, "-m", &p.path);
    add(&mut a, "--alias", &p.alias);
    add(
        &mut a,
        "--host",
        if settings.lan { "0.0.0.0" } else { "127.0.0.1" },
    );
    add(&mut a, "--port", settings.port);
    add(&mut a, "--api-key", &settings.api_key);
    if backend == "CUDA" {
        add(&mut a, "--device", "CUDA0");
    } else if backend == "CPU" {
        add(&mut a, "--device", "none");
    }
    add(&mut a, "--split-mode", "none");
    add(
        &mut a,
        "--gpu-layers",
        if backend == "CPU" {
            "0".into()
        } else {
            layers.to_ascii_lowercase()
        },
    );
    if backend != "CPU" && p.boolean("CpuMoe") {
        ensure!(
            c.flag("--cpu-moe"),
            "Runtime does not support CPU MoE placement"
        );
        let expert_layers = p.int("CpuMoeLayers").clamp(0, model.layers as i64);
        if model.architecture.eq_ignore_ascii_case("qwen4exp")
            && expert_layers > 0
            && expert_layers < model.layers as i64
            && c.flag("--n-cpu-moe")
        {
            add(&mut a, "--n-cpu-moe", expert_layers);
        } else {
            single(&mut a, "--cpu-moe");
        }
        if c.flag("--moe-cache") {
            add(
                &mut a,
                "--moe-cache",
                if model.architecture.eq_ignore_ascii_case("qwen4exp")
                    && !p.boolean("MoeCacheEnabled")
                {
                    "off"
                } else {
                    "auto"
                },
            );
        }
    }
    add(&mut a, "--fit", "off");
    if (model.has_ple || model.architecture.eq_ignore_ascii_case("qwen4exp"))
        && c.flag("--tensor-read-lazy")
    {
        add(&mut a, "--tensor-read-lazy", "on");
    }
    if model.validated_flash_next() && c.flag("--cache-ram") {
        add(
            &mut a,
            "--cache-ram",
            p.int("PromptCacheMiB").clamp(2048, 4096),
        );
    }
    add(
        &mut a,
        "--flash-attn",
        if p.boolean("FlashAttention") {
            "on"
        } else {
            "off"
        },
    );
    let (k, v) = effective_cache(p, model);
    if p.turbo_quant_enabled {
        ensure!(
            settings.show_turbo_quant_controls,
            "Show TurboQuant controls or turn TurboQuant off explicitly"
        );
        ensure!(
            backend == "CUDA" && p.runtime_id == crate::config::EXPERIMENTAL,
            "TurboQuant requires the experimental CUDA runtime"
        );
        ensure!(
            p.boolean("FlashAttention"),
            "TurboQuant requires Flash Attention"
        );
        ensure!(
            !model.architecture.eq_ignore_ascii_case("qwen4exp") || !k.starts_with("Turbo"),
            "Flash-Next indexer keys require ordinary Q8 K cache; use Quality-first"
        );
        let lower = help.to_ascii_lowercase();
        ensure!(
            lower.contains("turbo4")
                && (![&k, &v].iter().any(|s| s.eq_ignore_ascii_case("Turbo3"))
                    || lower.contains("turbo3")),
            "Runtime lacks the selected TurboQuant cache codec"
        );
    }
    for (flag, value) in [
        ("--cache-type-k", k.to_ascii_lowercase()),
        ("--cache-type-v", v.to_ascii_lowercase()),
        ("--ctx-size", ctx.to_string()),
        ("--batch-size", p.text("BatchSize")),
        ("--ubatch-size", p.text("UBatchSize")),
        ("--threads", p.text("Threads")),
        ("--threads-batch", p.text("ThreadsBatch")),
        ("--parallel", p.text("ParallelSlots")),
    ] {
        add(&mut a, flag, value);
    }
    if p.legacy || model.reasoning {
        add(
            &mut a,
            "--reasoning",
            if p.boolean("Thinking") { "on" } else { "off" },
        );
    }
    for (flag, key) in [
        ("--temp", "Temperature"),
        ("--top-p", "TopP"),
        ("--top-k", "TopK"),
        ("--min-p", "MinP"),
        ("--presence-penalty", "PresencePenalty"),
        ("--repeat-penalty", "RepeatPenalty"),
    ] {
        add(&mut a, flag, p.text(key));
    }
    if p.legacy {
        single(&mut a, "--cache-prompt");
        add(&mut a, "--cache-ram", p.int("PromptCacheMiB"));
        add(&mut a, "--image-min-tokens", p.int("ImageMinTokens"));
        single(&mut a, "--check-tensors");
    }
    single(&mut a, "--no-webui");
    single(&mut a, "--jinja");
    for (key, flag) in [
        ("Mmproj", "--mmproj"),
        ("ChatTemplate", "--chat-template-file"),
    ] {
        let path = p.text(key);
        if !path.trim().is_empty() {
            ensure!(
                Path::new(&path).is_file(),
                "Selected projector/template file is missing"
            );
            add(&mut a, flag, path);
        }
    }
    if (p.legacy || model.reasoning) && p.boolean("Thinking") {
        if c.flag("--reasoning-effort") {
            add(
                &mut a,
                "--reasoning-effort",
                p.text("ReasoningEffort").to_ascii_lowercase(),
            );
        }
        if p.boolean("PreserveThinking") {
            single(&mut a, "--reasoning-preserve");
        }
    }
    let mtp = mtp_active(p, model);
    let mut speculation = Vec::new();
    if mtp {
        let has_draft = !p.draft_model.trim().is_empty();
        ensure!(
            !has_draft || Path::new(&p.draft_model).is_file(),
            "The selected MTP head file is missing"
        );
        ensure!(
            !model.architecture.eq_ignore_ascii_case("qwen4exp")
                || model.mtp == "Supported"
                || has_draft,
            "Flash-Next MTP needs its separate draft-head GGUF"
        );
        let known = p
            .known_good
            .as_ref()
            .and_then(|v| v.get("MtpEnabled"))
            .and_then(serde_json::Value::as_bool)
            == Some(true);
        ensure!(
            model.mtp == "Supported"
                || has_draft
                || p.acceleration == "Force MTP (Experimental)"
                || (p.legacy && known),
            "MTP requires matching model evidence or an explicit experimental override"
        );
        ensure!(c.spec("draft-mtp"), "Runtime does not support draft-mtp");
        speculation.push("draft-mtp");
        if has_draft {
            add(
                &mut a,
                &c.required(&["--spec-draft-model", "--model-draft"])?,
                &p.draft_model,
            );
        }
        if backend == "CUDA" && c.flag("--spec-draft-ngl") {
            add(&mut a, "--spec-draft-ngl", 999);
        }
        if c.flag("--ctx-size-draft") {
            add(&mut a, "--ctx-size-draft", ctx.max(512));
        }
        if c.flag("--spec-draft-type-k") {
            add(&mut a, "--spec-draft-type-k", "q8_0");
            add(&mut a, "--spec-draft-type-v", "q8_0");
        }
        if c.flag("--spec-draft-p-min") {
            add(
                &mut a,
                "--spec-draft-p-min",
                p.number("MtpDraftPMin").clamp(0.0, 1.0),
            );
        }
    }
    if p.ngram != "Off" {
        ensure!(
            crate::config::NGRAMS.contains(&p.ngram.as_str()) && c.spec(&p.ngram),
            "Selected n-gram mode is unavailable in this runtime"
        );
        speculation.push(&p.ngram);
    }
    if !speculation.is_empty() {
        add(&mut a, "--spec-type", speculation.join(","));
        if mtp {
            add(
                &mut a,
                &c.required(&["--spec-draft-n-max", "--draft-max"])?,
                p.int("MtpDraftMax"),
            );
        }
    }
    let custom = regex::Regex::new(r#""[^"]*"|\S+"#)?
        .find_iter(&p.custom_arguments)
        .map(|s| s.as_str().trim_matches('"').to_string())
        .collect::<Vec<_>>();
    let allowed = [
        "--seed",
        "--temp",
        "--top-p",
        "--top-k",
        "--min-p",
        "--repeat-penalty",
        "--presence-penalty",
        "--frequency-penalty",
    ];
    for pair in custom.chunks(2) {
        ensure!(
            pair.len() == 2 && allowed.contains(&pair[0].as_str()) && !a.contains(&pair[0]),
            "Custom arguments allow numeric sampling flags only, without duplicates"
        );
        let value: f64 = pair[1].parse()?;
        ensure!(value.is_finite(), "Sampling values must be finite");
        add(&mut a, &pair[0], &pair[1]);
    }
    for flag in a.iter().filter(|a| a.starts_with("--")) {
        if !c.flag(flag) {
            bail!("Runtime does not recognize {flag}; select a compatible engine");
        }
    }
    Ok(a)
}
pub fn sanitized(args: &[String]) -> String {
    args.iter()
        .enumerate()
        .map(|(i, v)| {
            if i > 0
                && [
                    "--api-key",
                    "-m",
                    "--mmproj",
                    "--chat-template-file",
                    "--spec-draft-model",
                    "--model-draft",
                ]
                .contains(&args[i - 1].as_str())
            {
                "<redacted>".into()
            } else {
                v.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
