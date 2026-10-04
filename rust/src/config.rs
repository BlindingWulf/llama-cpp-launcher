use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub const BUNDLED: &str = "Bundled";
pub const EXPERIMENTAL: &str = "TurboQuant / Flash-Next (Experimental)";
pub const CACHE_TYPES: &[&str] = &[
    "F32", "F16", "BF16", "Q8_0", "Q5_1", "Q5_0", "Q4_1", "Q4_0", "IQ4_NL",
];
pub const NGRAMS: &[&str] = &[
    "Off",
    "ngram-simple",
    "ngram-map-k",
    "ngram-map-k4v",
    "ngram-mod",
    "ngram-cache",
];
pub const POLICIES: &[&str] = &["Relaxed", "Balanced", "Strict", "Off", "Custom"];

pub fn new_key() -> String {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).expect("Operating system random source unavailable");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn defaults() -> BTreeMap<String, Value> {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()) / 2;
    serde_json::from_value(json!({"ContextSize":4096,"NativeContextLimit":262144,
        "CacheK":"F16","CacheV":"F16","GpuLayers":"ALL","CpuMoe":false,
        "CpuMoeLayers":36,"MoeCacheEnabled":false,"WorkingSetLimitGiB":65,
        "Threads":threads.max(1),"ThreadsBatch":threads.max(1),"BatchSize":512,"UBatchSize":128,
        "FlashAttention":true,"MtpEnabled":false,"MtpDraftMax":3,"MtpDraftPMin":0.75,
        "Thinking":false,"ReasoningEffort":"medium","SamplingProfile":"custom",
        "Temperature":0.7,"TopP":0.8,"TopK":20,"MinP":0.0,"PresencePenalty":1.5,
        "RepeatPenalty":1.0,"PreserveThinking":false,"PromptCacheMiB":1024,
        "Mmproj":"","ChatTemplate":"","ParallelSlots":1,"MaxOutputTokens":2048,
        "ImageMinTokens":256}))
    .unwrap()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub path: String,
    pub alias: String,
    pub legacy: bool,
    pub options: BTreeMap<String, Value>,
    pub known_good: Option<Value>,
    pub acceleration: String,
    pub ngram: String,
    pub draft_model: String,
    pub runtime_id: String,
    pub turbo_quant_enabled: bool,
    pub turbo_quant_preset: String,
    pub turbo_quant_k: String,
    pub turbo_quant_v: String,
    pub custom_arguments: String,
    pub memory_safety: String,
    pub custom_vram_reserve_gi_b: f64,
    pub custom_ram_reserve_gi_b: f64,
    pub custom_over_budget_action: String,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name: "Model".into(),
            path: String::new(),
            alias: String::new(),
            legacy: false,
            options: defaults(),
            known_good: None,
            acceleration: "Auto".into(),
            ngram: "Off".into(),
            draft_model: String::new(),
            runtime_id: BUNDLED.into(),
            turbo_quant_enabled: false,
            turbo_quant_preset: "Quality-first".into(),
            turbo_quant_k: "Q8_0".into(),
            turbo_quant_v: "Turbo4".into(),
            custom_arguments: String::new(),
            memory_safety: "Balanced".into(),
            custom_vram_reserve_gi_b: 1.0,
            custom_ram_reserve_gi_b: 3.0,
            custom_over_budget_action: "Confirm".into(),
            extra: BTreeMap::new(),
        }
    }
}
impl Profile {
    pub fn text(&self, key: &str) -> String {
        self.options
            .get(key)
            .map(|v| match v {
                Value::String(s) => s.clone(),
                _ => v.to_string(),
            })
            .unwrap_or_default()
    }
    pub fn int(&self, key: &str) -> i64 {
        self.text(key).parse().unwrap_or(0)
    }
    pub fn number(&self, key: &str) -> f64 {
        self.text(key).parse().unwrap_or(0.0)
    }
    pub fn boolean(&self, key: &str) -> bool {
        self.options
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }
    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.options.insert(key.into(), value.into());
    }
    pub fn set_cache(&mut self, key: &str, value: &str) {
        self.turbo_quant_enabled = false;
        self.set(key, value);
    }
    pub fn set_thinking(&mut self, enabled: bool) {
        if self.legacy && enabled != self.boolean("Thinking") {
            self.set(
                "SamplingProfile",
                if enabled {
                    "thinking-agent"
                } else {
                    "fast-nonthinking"
                },
            );
            self.set("Temperature", if enabled { 1.0 } else { 0.7 });
            self.set("TopP", if enabled { 0.95 } else { 0.8 });
            self.set("TopK", 20);
            self.set("MinP", 0.0);
            self.set("PresencePenalty", if enabled { 0.0 } else { 1.5 });
            self.set("RepeatPenalty", 1.0);
            self.set("PreserveThinking", enabled);
        }
        self.set("Thinking", enabled);
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DetachedServer {
    pub process_id: u32,
    pub started_utc_ticks: i64,
    pub port: u16,
    pub profile_id: String,
    pub model_id: String,
    pub model_path: String,
    pub engine_path: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct StartupRecovery {
    pub profile_id: String,
    pub runtime_id: String,
    pub backend: String,
    pub started_utc: String,
    pub log_file: String,
    pub launch_summary: String,
    pub first_actionable_cause: String,
    pub exit_code: Option<i32>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Settings {
    pub schema_version: u32,
    pub theme: String,
    pub backend: String,
    pub default_memory_safety: String,
    pub models_directory: String,
    pub window_x: i32,
    pub window_y: i32,
    pub window_width: u32,
    pub window_height: u32,
    pub window_maximized: bool,
    pub welcome_done: bool,
    pub lan: bool,
    pub port: u16,
    pub api_key: String,
    pub active_id: String,
    pub startup_failed: bool,
    pub check_updates_on_open: bool,
    pub startup_recovery: Option<StartupRecovery>,
    pub detached_server: Option<DetachedServer>,
    pub show_turbo_quant_controls: bool,
    pub legacy_common: String,
    pub legacy_desktop: String,
    pub legacy_settings: String,
    pub qwen_sync_signature: String,
    pub models: Vec<Profile>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: 2,
            theme: "Dark".into(),
            backend: "Auto".into(),
            default_memory_safety: "Balanced".into(),
            models_directory: String::new(),
            window_x: i32::MIN,
            window_y: i32::MIN,
            window_width: 960,
            window_height: 800,
            window_maximized: false,
            welcome_done: false,
            lan: false,
            port: 8080,
            api_key: new_key(),
            active_id: String::new(),
            startup_failed: false,
            check_updates_on_open: false,
            startup_recovery: None,
            detached_server: None,
            show_turbo_quant_controls: false,
            legacy_common: String::new(),
            legacy_desktop: String::new(),
            legacy_settings: String::new(),
            qwen_sync_signature: String::new(),
            models: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}
pub fn read_settings(path: &Path) -> Result<Settings> {
    let raw: Value = serde_json::from_slice(&fs::read(path)?)?;
    let schema = raw
        .get("SchemaVersion")
        .and_then(Value::as_u64)
        .unwrap_or(1);
    if ![1, 2].contains(&schema) {
        bail!("Unsupported settings schema {schema}");
    }
    let mut settings: Settings = serde_json::from_value(raw.clone())?;
    if settings.port == 0 {
        bail!("Invalid server port");
    }
    if !POLICIES.contains(&settings.default_memory_safety.as_str()) {
        settings.default_memory_safety = "Balanced".into();
    }
    for (index, profile) in settings.models.iter_mut().enumerate() {
        if raw
            .get("Models")
            .and_then(|a| a.get(index))
            .and_then(|o| o.get("MemorySafety"))
            .is_none()
        {
            profile.memory_safety = "Off".into();
        }
        for (key, value) in defaults() {
            profile.options.entry(key).or_insert(value);
        }
        if schema == 1 {
            match profile.acceleration.as_str() {
                "MTP" => profile.acceleration = "On".into(),
                "N-gram (Experimental)" => profile.acceleration = "Off".into(),
                "Force MTP (Experimental)" => {}
                _ => profile.ngram = "Off".into(),
            }
        }
        if !POLICIES.contains(&profile.memory_safety.as_str()) {
            profile.memory_safety = "Balanced".into();
        }
        if !["Auto", "Off", "On", "Force MTP (Experimental)"]
            .contains(&profile.acceleration.as_str())
        {
            profile.acceleration = "Off".into();
        }
        if !NGRAMS.contains(&profile.ngram.as_str()) {
            profile.ngram = "Off".into();
        }
        if ![BUNDLED, EXPERIMENTAL].contains(&profile.runtime_id.as_str()) {
            profile.runtime_id = BUNDLED.into();
        }
        if !["Quality-first", "Balanced", "Memory saver", "Custom"]
            .contains(&profile.turbo_quant_preset.as_str())
        {
            profile.turbo_quant_preset = "Quality-first".into();
        }
        if !["Q8_0", "Turbo4", "Turbo3"].contains(&profile.turbo_quant_k.as_str()) {
            profile.turbo_quant_k = "Q8_0".into();
        }
        if !["Q8_0", "Turbo4", "Turbo3"].contains(&profile.turbo_quant_v.as_str()) {
            profile.turbo_quant_v = "Turbo4".into();
        }
        if !["Warn", "Confirm", "Block"].contains(&profile.custom_over_budget_action.as_str()) {
            profile.custom_over_budget_action = "Confirm".into();
        }
        if !profile.custom_vram_reserve_gi_b.is_finite()
            || !profile.custom_ram_reserve_gi_b.is_finite()
        {
            bail!("Invalid memory reserve");
        }
        profile.custom_vram_reserve_gi_b = profile.custom_vram_reserve_gi_b.clamp(0.0, 128.0);
        profile.custom_ram_reserve_gi_b = profile.custom_ram_reserve_gi_b.clamp(0.0, 1024.0);
    }
    settings.schema_version = 2;
    Ok(settings)
}

pub struct ConfigStore {
    pub root: PathBuf,
    pub value: Settings,
    pub notice: String,
}
impl ConfigStore {
    pub fn default_root() -> PathBuf {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
            .join("LlamaLauncherRust")
    }
    pub fn open(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root)?;
        let path = root.join("settings.json");
        let mut store = Self {
            root,
            value: Settings::default(),
            notice: String::new(),
        };
        if path.exists() {
            match read_settings(&path) {
                Ok(value) => store.value = value,
                Err(_) => {
                    let invalid = store
                        .root
                        .join(format!("settings.invalid-{}.json", uuid::Uuid::new_v4()));
                    fs::copy(&path, invalid)?;
                    match read_settings(&store.root.join("settings.json.bak")) {
                        Ok(value) => {
                            store.value = value;
                            store.notice =
                                "Recovered settings from the previous valid backup.".into();
                        }
                        Err(_) => {
                            store.notice =
                                "Invalid settings were preserved; new local settings are in use."
                                    .into()
                        }
                    }
                }
            }
        }
        Ok(store)
    }
    pub fn save(&self) -> Result<()> {
        atomic_json(&self.root.join("settings.json"), &self.value, true)
    }
    pub fn import(&mut self, path: &Path) -> Result<()> {
        let raw: Value = serde_json::from_slice(&fs::read(path)?)?;
        let next = if raw["SchemaVersion"].as_u64() == Some(3) {
            import_legacy(path, &raw)?
        } else {
            read_settings(path)
                .context("Select launcher settings (schema 1/2) or Qwen launcher schema 3")?
        };
        let previous = self.value.clone();
        self.value = next;
        // Process ownership is checked afresh in the new edition.
        self.value.detached_server = None;
        self.value.startup_recovery = None;
        self.value.startup_failed = false;
        if let Err(error) = self.save() {
            self.value = previous;
            return Err(error);
        }
        self.notice="Imported this device's profiles and connection settings explicitly. Original file preserved.".into();
        Ok(())
    }
}
pub fn atomic_json(path: &Path, value: &impl Serialize, backup: bool) -> Result<()> {
    let parent = path.parent().context("Settings need a parent directory")?;
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(".write-{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| -> Result<()> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(&serde_json::to_vec_pretty(value)?)?;
        file.sync_all()?;
        drop(file);
        if backup && path.exists() && serde_json::from_slice::<Value>(&fs::read(path)?).is_ok() {
            fs::copy(path, path.with_extension("json.bak"))?;
        }
        crate::platform::replace_file(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}
pub fn import_legacy(path: &Path, raw: &Value) -> Result<Settings> {
    let models = raw["Models"]
        .as_array()
        .context("Legacy settings need a Models array")?;
    let s = |key: &str| raw[key].as_str().unwrap_or("").to_string();
    let port = raw["Port"].as_u64().unwrap_or(8080);
    if !(1..=65535).contains(&port) {
        bail!("Invalid legacy server port");
    }
    let mut settings = Settings {
        lan: raw["LanAccess"].as_bool().unwrap_or(false),
        port: port as u16,
        api_key: s("ApiKey"),
        active_id: s("ActiveModelId"),
        welcome_done: true,
        models_directory: path
            .parent()
            .unwrap_or(Path::new("."))
            .to_string_lossy()
            .into(),
        legacy_common: path
            .with_file_name("Qwen3.8-Common.ps1")
            .to_string_lossy()
            .into(),
        legacy_desktop: s("QwenDesktop"),
        legacy_settings: s("QwenSettings"),
        ..Default::default()
    };
    for model in models {
        let entry = model.as_object().context("Invalid legacy profile")?;
        let mut options = defaults();
        for (key, value) in raw.as_object().context("Invalid legacy JSON")? {
            if ![
                "Models",
                "ApiKey",
                "QwenSettings",
                "QwenDesktop",
                "LlamaServer",
            ]
            .contains(&key.as_str())
            {
                options.insert(key.clone(), value.clone());
            }
        }
        for (key, value) in entry {
            if key != "SavedSettings" && key != "OptimizedDefaults" {
                options.insert(key.clone(), value.clone());
            }
        }
        if let Some(saved) = entry
            .get("SavedSettings")
            .or(entry.get("OptimizedDefaults"))
            .and_then(Value::as_object)
        {
            for (key, value) in saved {
                options.insert(key.clone(), value.clone());
            }
        }
        if model["Id"].as_str() == Some(&settings.active_id) {
            for key in defaults().keys() {
                if let Some(value) = raw.get(key) {
                    options.insert(key.clone(), value.clone());
                }
            }
        }
        let text = |key: &str| model[key].as_str().unwrap_or("").to_string();
        let mtp = options
            .get("MtpEnabled")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        settings.models.push(Profile {
            id: text("Id"),
            name: text("DisplayName"),
            path: text("Model"),
            alias: text("ModelAlias"),
            legacy: true,
            known_good: entry.get("OptimizedDefaults").cloned(),
            options,
            acceleration: if mtp { "On" } else { "Off" }.into(),
            memory_safety: "Off".into(),
            ..Default::default()
        });
    }
    Ok(settings)
}
