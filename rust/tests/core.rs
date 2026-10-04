// Mutate explicit fixture defaults to make each tested difference visible.
#![allow(clippy::field_reassign_with_default)]
use launcher::{
    arguments::*,
    config::*,
    engine::*,
    gguf::{self, ModelInfo},
    hardware::{Gpu, Hardware},
    memory::{self, Admission},
};
use serde_json::{Value, json};
use std::{fs, path::Path};
fn help() -> String {
    [
        "--alias",
        "--host",
        "--port",
        "--api-key",
        "--device",
        "--split-mode",
        "--gpu-layers",
        "--fit",
        "--flash-attn",
        "--cache-type-k",
        "--cache-type-v",
        "--ctx-size",
        "--batch-size",
        "--ubatch-size",
        "--threads",
        "--threads-batch",
        "--parallel",
        "--temp",
        "--top-p",
        "--top-k",
        "--min-p",
        "--presence-penalty",
        "--repeat-penalty",
        "--no-webui",
        "--jinja",
        "--cpu-moe",
        "--n-cpu-moe",
        "--moe-cache",
        "--cache-ram",
        "--tensor-read-lazy",
        "--reasoning",
        "--reasoning-effort",
        "--reasoning-preserve",
        "--spec-draft-model",
        "--spec-draft-ngl",
        "--ctx-size-draft",
        "--spec-draft-type-k",
        "--spec-draft-type-v",
        "--spec-draft-p-min",
        "--spec-draft-n-max",
        "--check-tensors",
        "--image-min-tokens",
        "--cache-prompt",
        "--seed",
        "--frequency-penalty",
        "--mmproj",
        "--chat-template-file",
    ]
    .iter()
    .map(|s| format!("{s} VALUE\n"))
    .collect::<String>()
        + "--spec-type [draft-mtp,ngram-simple,ngram-map-k,ngram-map-k4v,ngram-mod,ngram-cache]\n Cache types turbo4 turbo3"
}
fn model() -> ModelInfo {
    ModelInfo {
        architecture: "llama".into(),
        layers: 32,
        native_context: 32768,
        kv_heads: 8,
        key_length: 128,
        value_length: 128,
        bytes: 8 * 1073741824,
        mtp: "Unknown".into(),
        ..Default::default()
    }
}
fn hardware() -> Hardware {
    Hardware {
        cores: 8,
        ram_gib: 64.,
        available_ram_gib: 52.,
        gpus: vec![Gpu {
            total_gib: 24.,
            available_gib: 22.,
            estimated: false,
            ..Default::default()
        }],
        ..Default::default()
    }
}
fn option<'a>(args: &'a [String], flag: &str) -> &'a str {
    args[args.iter().position(|s| s == flag).unwrap() + 1].as_str()
}
#[test]
fn fresh_install_is_private() {
    let a = Settings::default();
    let b = Settings::default();
    assert!(!a.lan);
    assert!(!a.check_updates_on_open);
    assert!(a.models.is_empty());
    assert!(a.legacy_common.is_empty());
    assert!(a.legacy_settings.is_empty());
    assert!(a.models_directory.is_empty());
    assert_ne!(a.api_key, b.api_key);
    assert_eq!(a.api_key.len(), 64);
    assert!(a.api_key.chars().all(|c| c.is_ascii_hexdigit()));
}
#[test]
fn settings_schema_and_unknown_fields_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let mut raw = serde_json::to_value(Settings::default()).unwrap();
    raw["FutureField"] = json!({"v":4});
    raw["Models"] = json!([{ "Id":"profile", "FutureProfile":true,"Options":{"FutureOption":19},"CustomVramReserveGiB":2.5 }]);
    fs::write(&path, raw.to_string()).unwrap();
    let s = read_settings(&path).unwrap();
    assert_eq!(s.models[0].memory_safety, "Off");
    assert_eq!(s.models[0].int("ContextSize"), 4096);
    assert_eq!(s.models[0].int("FutureOption"), 19);
    assert_eq!(s.models[0].custom_vram_reserve_gi_b, 2.5);
    let round = serde_json::to_value(s).unwrap();
    assert_eq!(round["FutureField"]["v"], 4);
    assert_eq!(round["Models"][0]["FutureProfile"], true);
}
#[test]
fn corrupt_settings_preserved_and_backup_recovered() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ConfigStore::open(dir.path().into()).unwrap();
    store.value.theme = "Midnight".into();
    store.save().unwrap();
    store.value.theme = "Light".into();
    store.save().unwrap();
    fs::write(dir.path().join("settings.json"), "broken").unwrap();
    let recovered = ConfigStore::open(dir.path().into()).unwrap();
    assert_eq!(recovered.value.theme, "Midnight");
    assert!(recovered.notice.contains("backup"));
    assert!(fs::read_dir(dir.path()).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("settings.invalid-")
    }));
}
#[test]
fn future_schema_and_bad_ports_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.json");
    for v in [
        json!({"SchemaVersion":99}),
        json!({"SchemaVersion":2,"Port":0}),
        json!({"SchemaVersion":2,"Port":65536}),
        json!({"SchemaVersion":2,"Models":[null]}),
    ] {
        fs::write(&path, v.to_string()).unwrap();
        assert!(read_settings(&path).is_err());
    }
}
#[test]
fn import_is_explicit_and_original_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("old.json");
    let mut s = Settings::default();
    s.lan = true;
    s.detached_server = Some(DetachedServer {
        process_id: 999,
        ..Default::default()
    });
    let text = serde_json::to_string(&s).unwrap();
    fs::write(&old, &text).unwrap();
    let mut store = ConfigStore::open(dir.path().join("new")).unwrap();
    assert!(!store.value.lan);
    store.import(&old).unwrap();
    assert!(store.value.lan);
    assert_eq!(store.value.api_key, s.api_key);
    assert!(store.value.detached_server.is_none());
    assert_eq!(fs::read_to_string(old).unwrap(), text);
}
#[test]
fn legacy_qwen_import_preserves_active_options() {
    let raw = json!({"SchemaVersion":3,"ActiveModelId":"a","ContextSize":8192,"LanAccess":false,"Port":8081,"ApiKey":"fixture-key","Models":[{"Id":"a","Model":"C:/Models/sample.gguf","DisplayName":"Sample","ModelAlias":"sample","OptimizedDefaults":{"ContextSize":2048},"SavedSettings":{"ContextSize":4096,"MtpEnabled":false}}]});
    let s = import_legacy(Path::new("C:/Models/settings.json"), &raw).unwrap();
    assert_eq!(s.models[0].int("ContextSize"), 8192);
    assert_eq!(s.models[0].memory_safety, "Off");
    assert!(s.models[0].legacy);
    assert_eq!(s.port, 8081);
    assert!(!s.models[0].options.contains_key("ApiKey"));
}
#[test]
fn unknown_selectors_normalized() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.json");
    fs::write(&path,json!({"SchemaVersion":2,"Models":[{"RuntimeId":"x","Acceleration":"x","Ngram":"x","TurboQuantPreset":"x","CustomOverBudgetAction":"x"}]}).to_string()).unwrap();
    let s = read_settings(&path).unwrap();
    assert_eq!(s.models[0].runtime_id, BUNDLED);
    assert_eq!(s.models[0].acceleration, "Off");
    assert_eq!(s.models[0].ngram, "Off");
    assert_eq!(s.models[0].custom_over_budget_action, "Confirm");
}
#[test]
fn exact_help_flags_and_removed_options() {
    let c = Capabilities::new(
        "-c, --ctx-size N   context\n--model-draft MODEL\n--old VALUE\n  argument has been removed\n--spec-type [draft-mtp,ngram-simple]\n",
    );
    assert!(c.flag("--ctx-size"));
    assert!(!c.flag("--ctx"));
    assert!(!c.flag("--old"));
    assert!(c.spec("ngram-simple"));
    assert!(!c.spec("ngram-cache"));
}
#[test]
fn every_ordinary_cache_value_applies_exactly() {
    let s = Settings::default();
    for cache in CACHE_TYPES {
        let mut p = Profile::default();
        p.turbo_quant_enabled = true;
        p.set_cache("CacheK", cache);
        p.set_cache("CacheV", cache);
        assert!(!p.turbo_quant_enabled);
        let args = build(&p, &s, &model(), "CPU", &help()).unwrap();
        assert_eq!(option(&args, "--cache-type-k"), cache.to_lowercase());
        assert_eq!(option(&args, "--cache-type-v"), cache.to_lowercase());
        assert_eq!(option(&args, "--gpu-layers"), "0");
    }
}
#[test]
fn ngram_modes_never_assume_runtime_support() {
    for mode in NGRAMS.iter().skip(1) {
        let mut p = Profile::default();
        p.acceleration = "Off".into();
        p.ngram = (*mode).into();
        let a = build(&p, &Settings::default(), &model(), "CPU", &help()).unwrap();
        assert_eq!(option(&a, "--spec-type"), *mode);
        assert!(
            build(
                &p,
                &Settings::default(),
                &model(),
                "CPU",
                &help().replace(mode, "missing")
            )
            .is_err()
        );
    }
}
#[test]
fn mtp_combines_with_ngram_and_matches_context() {
    let mut m = model();
    m.mtp = "Supported".into();
    let mut p = Profile::default();
    p.set("ContextSize", 32768);
    p.ngram = "ngram-simple".into();
    let a = build(&p, &Settings::default(), &m, "CUDA", &help()).unwrap();
    assert_eq!(option(&a, "--spec-type"), "draft-mtp,ngram-simple");
    assert_eq!(option(&a, "--ctx-size-draft"), "32768");
    assert_eq!(option(&a, "--spec-draft-type-k"), "q8_0");
}
#[test]
fn mtp_needs_evidence_and_a_real_draft_file() {
    let mut p = Profile::default();
    p.acceleration = "On".into();
    assert!(build(&p, &Settings::default(), &model(), "CPU", &help()).is_err());
    p.draft_model = "C:/Models/missing.gguf".into();
    assert!(build(&p, &Settings::default(), &model(), "CPU", &help()).is_err());
    p.draft_model.clear();
    p.acceleration = "Force MTP (Experimental)".into();
    assert!(build(&p, &Settings::default(), &model(), "CPU", &help()).is_ok());
}
#[test]
fn custom_flags_cannot_change_binding_models_or_keys() {
    for input in [
        "--host 0.0.0.0",
        "--api-key injected",
        "--port 9000",
        "--model evil",
        "--temp 0.5",
        "--seed NaN",
        "--seed 1 --seed 2",
        "--seed 1;whoami",
    ] {
        let mut p = Profile::default();
        p.custom_arguments = input.into();
        assert!(
            build(&p, &Settings::default(), &model(), "CPU", &help()).is_err(),
            "{input}"
        );
    }
    let mut p = Profile::default();
    p.custom_arguments = "--seed 42".into();
    assert!(build(&p, &Settings::default(), &model(), "CPU", &help()).is_ok());
}
#[test]
fn invalid_parameters_do_not_launch() {
    for (key, value) in [
        ("ContextSize", json!(1)),
        ("UBatchSize", json!(100000)),
        ("ParallelSlots", json!(0)),
        ("Threads", json!(0)),
        ("TopP", json!(2)),
        ("Temperature", json!("NaN")),
        ("GpuLayers", json!("-1")),
        ("CacheK", json!("broken")),
    ] {
        let mut p = Profile::default();
        p.options.insert(key.into(), value);
        assert!(
            build(&p, &Settings::default(), &model(), "CPU", &help()).is_err(),
            "{key}"
        );
    }
    let mut s = Settings::default();
    s.lan = true;
    s.api_key.clear();
    assert!(build(&Profile::default(), &s, &model(), "CPU", &help()).is_err());
}
#[test]
fn generic_sampling_controls_are_applied() {
    let mut p = Profile::default();
    p.set("TopP", 0.93);
    p.set("TopK", 40);
    p.set("PresencePenalty", 0.2);
    let a = build(&p, &Settings::default(), &model(), "CPU", &help()).unwrap();
    assert_eq!(option(&a, "--top-p"), "0.93");
    assert_eq!(option(&a, "--top-k"), "40");
    assert_eq!(option(&a, "--presence-penalty"), "0.2");
}
#[test]
fn command_summary_redacts_paths_and_keys() {
    let mut p = Profile::default();
    p.path = "C:/Models/private-file.gguf".into();
    let mut s = Settings::default();
    s.api_key = "private-test-key".into();
    let a = build(&p, &s, &model(), "CPU", &help()).unwrap();
    let summary = sanitized(&a);
    assert!(!summary.contains(&p.path));
    assert!(!summary.contains(&s.api_key));
    assert!(summary.contains("<redacted>"));
}
#[test]
fn turbo_requires_explicit_runtime_and_controls() {
    let mut p = Profile::default();
    p.turbo_quant_enabled = true;
    let mut s = Settings::default();
    assert!(build(&p, &s, &model(), "CUDA", &help()).is_err());
    s.show_turbo_quant_controls = true;
    p.runtime_id = EXPERIMENTAL.into();
    assert!(build(&p, &s, &model(), "CUDA", &help()).is_ok());
    assert!(build(&p, &s, &model(), "CPU", &help()).is_err());
    let mut m = model();
    m.architecture = "qwen4exp".into();
    p.turbo_quant_preset = "Balanced".into();
    assert!(build(&p, &s, &m, "CUDA", &help()).is_err());
}
#[test]
fn memory_policies_are_monotonic() {
    let h = hardware();
    let m = model();
    let mut p = Profile::default();
    let mut before = f64::INFINITY;
    for policy in ["Relaxed", "Balanced", "Strict"] {
        p.memory_safety = policy.into();
        let e = memory::calculate(&m, &p, &h, "CUDA");
        assert!(e.headroom <= before);
        before = e.headroom;
    }
    p.memory_safety = "Off".into();
    assert_eq!(
        memory::calculate(&m, &p, &h, "CUDA").admission,
        Admission::Allow
    );
}
#[test]
fn cpu_memory_checks_use_ram() {
    let mut h = hardware();
    h.available_ram_gib = 1.;
    let p = Profile::default();
    let e = memory::calculate(&model(), &p, &h, "CPU");
    assert_eq!(e.vram, 0.);
    assert!(e.over);
    assert_eq!(e.admission, Admission::Confirm);
}
#[test]
fn unknown_future_ple_recipe_is_preserved() {
    let mut m = model();
    m.has_ple = true;
    m.architecture = "qwen4".into();
    let mut p = Profile::default();
    p.set("CpuMoe", true);
    let before = serde_json::to_value(&p).unwrap();
    assert!(!memory::optimize(&mut p, &m, &hardware(), "CUDA"));
    assert_eq!(serde_json::to_value(&p).unwrap(), before);
    let e = memory::calculate(&m, &p, &hardware(), "CUDA");
    assert!(e.approximate);
    assert!(e.ram >= m.gib());
}
#[test]
fn optimizer_obeys_hardware_and_context_caps() {
    let mut p = Profile::default();
    assert!(memory::optimize(&mut p, &model(), &hardware(), "CUDA"));
    assert!(p.int("ContextSize") <= 32768);
    assert_eq!(p.text("CacheK"), "Q8_0");
    assert_eq!(p.int("Threads"), 8);
    assert!(p.int("UBatchSize") <= p.int("BatchSize"));
}
#[test]
fn manifest_paths_reject_traversal_and_absolute_paths() {
    for path in [
        "../evil.dll",
        "cpu/../x",
        "C:/x",
        "/x",
        "\\x",
        "cpu//x",
        "cpu/./x",
        "cpu/x:stream",
    ] {
        assert!(safe_relative(path).is_err(), "{path}");
    }
    assert!(safe_relative("cpu/llama-server.exe").is_ok());
}
#[test]
fn failed_staging_does_not_switch_engine() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("bundle");
    fs::create_dir_all(&bundle).unwrap();
    fs::write(bundle.join("fake.dll"), "fixture").unwrap();
    fs::write(
        bundle.join("manifest.json"),
        json!({"fake.dll":"0".repeat(64)}).to_string(),
    )
    .unwrap();
    let mut e = Engines::new(dir.path().join("app"), dir.path().join("data"));
    let root = e.root();
    assert!(e.stage(&bundle, "CPU").is_err());
    assert_eq!(e.root(), root);
    assert!(!dir.path().join("data/engine-state.json").exists());
}
#[test]
fn release_metadata_must_be_complete_and_trusted() {
    let raw = json!({"draft":false,"prerelease":false,"tag_name":"b1234","html_url":"https://github.com/ggml-org/llama.cpp/releases/tag/b1234","assets":[]});
    assert!(parse_release(&raw).is_err());
    let mut full = raw.clone();
    full["assets"]=json!(["llama-b1234-bin-win-cpu-x64.zip","llama-b1234-bin-win-cuda-12.4-x64.zip","cudart-llama-bin-win-cuda-12.4-x64.zip","llama-b1234-bin-win-vulkan-x64.zip"].iter().map(|n|json!({"name":n,"size":12,"digest":format!("sha256:{}","a".repeat(64)),"browser_download_url":format!("https://github.com/ggml-org/llama.cpp/releases/download/b1234/{n}")})).collect::<Vec<_>>());
    assert!(parse_release(&full).is_ok());
    full["assets"][0]["digest"] = Value::Null;
    assert!(parse_release(&full).is_err());
}
#[test]
fn qwen_config_uses_actual_running_identity() {
    let mut p = Profile::default();
    p.alias = "selected".into();
    p.set("ContextSize", 32768);
    let s = Settings::default();
    let live = launcher::runtime::Live {
        model_id: "actual".into(),
        context: 8192,
        ..Default::default()
    };
    let config = launcher::integration::qwen_configuration(
        &s,
        &p,
        Path::new("C:/App/llama-server.exe"),
        &live,
    );
    assert_eq!(config["ModelAlias"], "actual");
    assert_eq!(config["ContextSize"], 8192);
    assert_eq!(config["Host"], "127.0.0.1");
    assert_eq!(config["ApiKey"], s.api_key);
}
#[test]
fn process_identity_cannot_be_reused() {
    let a = launcher::platform::Identity {
        pid: 9,
        started: 1,
        exe: "C:/App/server.exe".into(),
    };
    let mut b = a.clone();
    b.started = 2;
    assert!(!launcher::platform::same_identity(&a, &b));
    b.started = 1;
    b.exe = "C:/Other/server.exe".into();
    assert!(!launcher::platform::same_identity(&a, &b));
}
fn string(bytes: &mut Vec<u8>, s: &str) {
    bytes.extend((s.len() as u64).to_le_bytes());
    bytes.extend(s.as_bytes());
}
fn gguf_fixture(path: &Path, fields: &[(&str, Value)], names: &[&str]) {
    let mut b = vec![];
    b.extend(0x46554747u32.to_le_bytes());
    b.extend(3u32.to_le_bytes());
    b.extend((names.len() as u64).to_le_bytes());
    b.extend((fields.len() as u64).to_le_bytes());
    for (key, value) in fields {
        string(&mut b, key);
        if let Some(s) = value.as_str() {
            b.extend(8u32.to_le_bytes());
            string(&mut b, s);
        } else {
            b.extend(10u32.to_le_bytes());
            b.extend(value.as_u64().unwrap().to_le_bytes());
        }
    }
    for name in names {
        string(&mut b, name);
        b.extend(1u32.to_le_bytes());
        b.extend(4u64.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(0u64.to_le_bytes());
    }
    b.extend([0; 32]);
    fs::write(path, b).unwrap();
}
#[test]
fn gguf_metadata_drives_future_architecture_and_ngram() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("ordinary-name.gguf");
    gguf_fixture(
        &p,
        &[
            ("general.architecture", json!("qwen4")),
            ("qwen4.context_length", json!(262144)),
            ("qwen4.block_count", json!(48)),
            ("qwen4.ple.width", json!(32)),
        ],
        &["per_layer_token_embd.weight", "mtp.foo"],
    );
    let m = gguf::inspect(&p).unwrap();
    assert_eq!(m.architecture, "qwen4");
    assert_eq!(m.native_context, 262144);
    assert!(m.has_ple);
    assert_eq!(m.mtp, "Supported");
    assert_eq!(m.parameters, 8);
    assert!(!m.validated_flash_next());
}
#[test]
fn model_filename_never_promises_mtp() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("Qwen4-27B-MTP.gguf");
    gguf_fixture(
        &p,
        &[("general.architecture", json!("future"))],
        &["blk.0.weight"],
    );
    assert_eq!(gguf::inspect(&p).unwrap().mtp, "Unknown");
}
#[test]
fn zero_mtp_metadata_is_respected() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("sample.gguf");
    gguf_fixture(
        &p,
        &[
            ("general.architecture", json!("llama")),
            ("llama.nextn_predict_layers", json!(0)),
        ],
        &[],
    );
    assert_eq!(gguf::inspect(&p).unwrap().mtp, "Unavailable");
}
#[test]
fn malformed_and_truncated_gguf_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("sample.gguf");
    for bytes in [vec![], vec![0; 24], {
        let mut b = 0x46554747u32.to_le_bytes().to_vec();
        b.extend(99u32.to_le_bytes());
        b.extend([0; 16]);
        b
    }] {
        fs::write(&p, bytes).unwrap();
        assert!(gguf::inspect(&p).is_err());
    }
    gguf_fixture(&p, &[("general.architecture", json!("llama"))], &["x"]);
    let all = fs::read(&p).unwrap();
    for size in [8, 24, 25, 40, all.len() - 40] {
        fs::write(&p, &all[..size]).unwrap();
        assert!(gguf::inspect(&p).is_err(), "size {size}");
    }
}
#[test]
fn all_model_shards_are_required_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("sample-00001-of-00002.gguf");
    let fields = |i| {
        vec![
            ("general.architecture", json!("llama")),
            ("split.count", json!(2)),
            ("split.no", json!(i)),
            ("split.tensors.count", json!(2)),
        ]
    };
    gguf_fixture(&p, &fields(0), &["a"]);
    assert!(gguf::inspect(&p).is_err());
    let second = p.with_file_name("sample-00002-of-00002.gguf");
    gguf_fixture(&second, &fields(1), &["b"]);
    let m = gguf::inspect(&p).unwrap();
    assert_eq!(m.parameters, 8);
    assert_eq!(
        m.bytes,
        fs::metadata(&p).unwrap().len() + fs::metadata(second).unwrap().len()
    );
}

#[test]
fn unsafe_zip_paths_are_rejected_before_writing_payload() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("bad.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    zip.start_file("../outside.dll", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"fixture").unwrap();
    zip.finish().unwrap();
    assert!(extract(&archive, &dir.path().join("out")).is_err());
    assert!(!dir.path().join("outside.dll").exists());
}
#[test]
fn current_port_owner_is_detected_without_any_desktop_input() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    assert!(
        launcher::platform::port_owners(port)
            .unwrap()
            .contains(&std::process::id())
    );
}
#[test]
fn stale_process_identity_cannot_terminate_a_current_process() {
    let mut identity = launcher::platform::identity(std::process::id()).unwrap();
    identity.started += 1;
    assert!(launcher::platform::terminate(&identity).is_err());
}

#[test]
fn qwen_bridge_runs_hidden_against_isolated_files() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("compatibility 'fixture'.ps1");
    let output = dir.path().join("qwen settings.json");
    fs::write(&script,"function Sync-QwenCodeSettings { param($Config) $Config | ConvertTo-Json -Depth 20 | Set-Content -LiteralPath $Config.QwenSettings }\n").unwrap();
    fs::write(&output, "{}").unwrap();
    let mut store = ConfigStore::open(dir.path().join("launcher")).unwrap();
    store.value.legacy_common = script.to_string_lossy().into();
    store.value.legacy_settings = output.to_string_lossy().into();
    let profile = Profile::default();
    let live = launcher::runtime::Live {
        model_id: "verified-model".into(),
        context: 8192,
        ..Default::default()
    };
    launcher::integration::sync_qwen(
        &mut store,
        &profile,
        Path::new("C:/App/llama-server.exe"),
        &live,
    )
    .unwrap();
    let result: Value = serde_json::from_slice(&fs::read(output).unwrap())
        .or_else(|_| {
            let bytes = fs::read(dir.path().join("qwen settings.json")).unwrap();
            serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
        })
        .unwrap();
    assert_eq!(result["ModelAlias"], "verified-model");
    assert_eq!(result["ContextSize"], 8192);
    assert!(!fs::read_dir(&store.root).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("qwen-sync-")
    }));
}
#[test]
fn occupied_port_prevents_spawning_a_server() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("fixture.gguf");
    fs::write(&file, "synthetic file").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut store = ConfigStore::open(dir.path().join("settings")).unwrap();
    store.value.port = listener.local_addr().unwrap().port();
    let profile = Profile {
        path: file.to_string_lossy().into(),
        alias: "fixture".into(),
        ..Default::default()
    };
    let mut runtime = launcher::runtime::Runtime::default();
    let engines = Engines::new(dir.path().join("no-engine"), store.root.clone());
    let error = runtime
        .start(
            &mut store,
            &profile,
            &model(),
            "CPU",
            &engines,
            &Probe::default(),
        )
        .unwrap_err();
    assert!(error.to_string().contains("occupied"));
    assert!(!runtime.active());
    assert!(
        launcher::platform::port_owners(store.value.port)
            .unwrap()
            .contains(&std::process::id())
    );
}

#[test]
fn startup_failure_diagnostics_redact_the_api_key() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = ConfigStore::open(dir.path().into()).unwrap();
    let secret = store.value.api_key.clone();
    let mut runtime = launcher::runtime::Runtime::default();
    runtime
        .fail(&mut store, &format!("fixture error {secret}"))
        .unwrap();
    assert!(store.value.startup_failed);
    assert!(!runtime.status.message.contains(&secret));
    assert!(
        !store
            .value
            .startup_recovery
            .as_ref()
            .unwrap()
            .first_actionable_cause
            .contains(&secret)
    );
}
