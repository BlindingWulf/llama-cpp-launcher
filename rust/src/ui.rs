use crate::{
    config::{
        BUNDLED, CACHE_TYPES, ConfigStore, EXPERIMENTAL, NGRAMS, POLICIES, Profile, Settings,
    },
    engine::{Engines, Release},
    gguf::{self, ModelInfo},
    hardware::{self, Hardware},
    memory::{self, Admission, Estimate},
    runtime::{Runtime, Status},
};
use eframe::egui::{self, Color32, Rect, Response};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub hardware: Hardware,
    pub model: Option<ModelInfo>,
    pub backend: String,
    pub engine_version: String,
    pub runtime: Status,
    pub estimate: Option<Estimate>,
    pub busy: bool,
    pub message: String,
    pub can_rollback: bool,
    pub release: Option<Release>,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Save,
    Start(bool, bool),
    Stop,
    Analyze,
    Optimize,
    Safe,
    Add,
    Remove,
    Import,
    SelectFile(&'static str),
    Stage,
    Rollback,
    CheckUpdate,
    InstallUpdate,
    Qwen,
    Shortcut,
    Firewall,
    Shutdown,
}
enum Command {
    Action(Action, Settings, Option<PathBuf>),
}
enum Event {
    Snapshot(Box<Snapshot>),
    Settings(Box<Settings>),
    Closed,
}
#[derive(Clone, Debug)]
pub struct Control {
    pub id: egui::Id,
    pub rect: Rect,
    pub hovered: bool,
    pub fill: Color32,
    pub choices: BTreeMap<String, Rect>,
}
pub struct View {
    pub settings: Settings,
    pub snapshot: Snapshot,
    pub page: usize,
    pub controls: BTreeMap<String, Control>,
    pub confirm_memory: bool,
    pub confirm_restart: bool,
    pub confirm_remove: bool,
    pub confirm_import: Option<PathBuf>,
    pub confirm_update: bool,
    pub show_key: bool,
    pub message: String,
}
impl View {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            snapshot: Snapshot::default(),
            page: 0,
            controls: BTreeMap::new(),
            confirm_memory: false,
            confirm_restart: false,
            confirm_remove: false,
            confirm_import: None,
            confirm_update: false,
            show_key: false,
            message: String::new(),
        }
    }
    pub fn style(&self, ctx: &egui::Context) {
        let mut visuals = if self.settings.theme == "Light" {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        if self.settings.theme == "Midnight" {
            visuals.panel_fill = Color32::from_rgb(13, 20, 34);
            visuals.window_fill = Color32::from_rgb(18, 27, 42);
        }
        visuals.widgets.hovered.bg_fill = if self.settings.theme == "Light" {
            Color32::from_rgb(197, 222, 249)
        } else {
            Color32::from_rgb(37, 76, 115)
        };
        visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
        visuals.widgets.hovered.bg_stroke.color = Color32::from_rgb(83, 162, 240);
        visuals.widgets.active.bg_fill = Color32::from_rgb(40, 93, 149);
        visuals.selection.bg_fill = Color32::from_rgb(40, 93, 149);
        ctx.set_visuals(visuals);
    }
    pub fn render(&mut self, root: &mut egui::Ui) -> Vec<Action> {
        self.style(root.ctx());
        self.controls.clear();
        let mut actions = Vec::new();
        egui::CentralPanel::default().show(root, |ui| {
            ui.heading("llama.cpp Launcher · Rust");
            ui.horizontal(|ui| {
                let pid = self.snapshot.runtime.pid.map(|p| format!("PID {p}")).unwrap_or_default();
                ui.label(format!("{}  {}", self.snapshot.runtime.state, pid));
                if self.snapshot.busy { ui.spinner(); }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("v{}", crate::VERSION));
                });
            });
            ui.horizontal_wrapped(|ui| {
                for (index, name) in ["Models", "Advanced", "Network", "Logs", "About"].iter().enumerate() {
                    if ui.selectable_label(self.page == index, *name).clicked() { self.page = index; }
                }
            });
            ui.separator();
            if !self.message.is_empty() { ui.colored_label(Color32::from_rgb(237, 180, 77), &self.message); }
            if !self.snapshot.message.is_empty() { ui.label(&self.snapshot.message); }
            if !self.snapshot.runtime.message.is_empty() { ui.label(&self.snapshot.runtime.message); }
            egui::ScrollArea::vertical().id_salt("content").show(ui, |ui| {
                match self.page {
                    0 | 1 => { ui.add_enabled_ui(!self.snapshot.busy, |ui| self.profile_page(ui, &mut actions)); }
                    2 => { ui.add_enabled_ui(!self.snapshot.busy, |ui| self.network(ui, &mut actions)); }
                    3 => {
                        ui.label("Configured secrets and paths are redacted here. Engine log files stay in this device's settings folder.");
                        let mut logs = self.snapshot.runtime.logs.clone();
                        ui.add(egui::TextEdit::multiline(&mut logs).font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY).desired_rows(24).interactive(false));
                    }
                    _ => self.about(ui, &mut actions),
                }
            });
        });
        let context = root.ctx();
        if self.confirm_memory {
            egui::Window::new("Memory estimate exceeds available budget").collapsible(false).resizable(false).show(context, |ui| {
                ui.label("Loading may fail or become slow. Your selected settings will be used exactly.");
                if ui.button("Launch anyway").clicked() {
                    self.confirm_memory = false;
                    actions.push(Action::Start(true, self.confirm_restart));
                }
                if ui.button("Cancel").clicked() { self.confirm_memory = false; }
            });
        }
        if self.confirm_remove {
            egui::Window::new("Remove selected profile?")
                .collapsible(false)
                .show(context, |ui| {
                    ui.label("The GGUF file stays on disk.");
                    if ui.button("Remove profile").clicked() {
                        let running = self.snapshot.runtime.pid.is_some()
                            && self
                                .snapshot
                                .runtime
                                .profile
                                .as_ref()
                                .is_some_and(|p| p.id == self.settings.active_id);
                        if running {
                            self.message = "Stop this model before removing its profile.".into();
                        } else {
                            self.settings
                                .models
                                .retain(|p| p.id != self.settings.active_id);
                            self.settings.active_id = self
                                .settings
                                .models
                                .first()
                                .map(|p| p.id.clone())
                                .unwrap_or_default();
                            actions.extend([Action::Save, Action::Analyze]);
                        }
                        self.confirm_remove = false;
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_remove = false;
                    }
                });
        }
        if self.confirm_import.is_some() {
            egui::Window::new("Import settings from this device?").collapsible(false).show(context, |ui| {
                ui.label("This explicitly imports profiles, API key, LAN preference, and Qwen paths. Your original file is preserved.");
                if ui.button("Import selected settings").clicked() { actions.push(Action::Import); }
                if ui.button("Cancel").clicked() { self.confirm_import = None; }
            });
        }
        if self.confirm_update {
            egui::Window::new("Install checked engine update?").collapsible(false).show(context, |ui| {
                if let Some(release) = &self.snapshot.release {
                    let bytes: u64 = release.assets.iter().map(|a| a.size).sum();
                    ui.label(format!("{} · {:.1} MiB download", release.tag, bytes as f64 / 1048576.));
                }
                ui.label("Stop the server first. The previous engine remains available for rollback.");
                if ui.button("Verify and install").clicked() {
                    self.confirm_update = false;
                    actions.push(Action::InstallUpdate);
                }
                if ui.button("Cancel").clicked() { self.confirm_update = false; }
            });
        }
        actions
    }

    fn profile_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Add GGUF model…").clicked() {
                actions.push(Action::Add);
            }
            if ui.button("Import profiles…").clicked() {
                actions.push(Action::Import);
            }
            if !self.settings.models.is_empty() && ui.button("Remove profile").clicked() {
                self.confirm_remove = true;
            }
        });
        if self.settings.models.is_empty() {
            ui.add_space(16.);
            ui.label("Add a GGUF to create a local model profile. Each installation starts empty, with a fresh API key and localhost access.");
            return;
        }
        let before = self.settings.active_id.clone();
        let items = self
            .settings
            .models
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect::<Vec<_>>();
        let mut profile_choices = BTreeMap::new();
        let response = egui::ComboBox::from_id_salt("profile")
            .selected_text(
                items
                    .iter()
                    .find(|p| p.0 == before)
                    .map(|p| p.1.as_str())
                    .unwrap_or("Choose profile"),
            )
            .width(340.)
            .show_ui(ui, |ui| {
                for (id, name) in &items {
                    let r = ui.selectable_value(&mut self.settings.active_id, id.clone(), name);
                    profile_choices.insert(id.clone(), r.rect);
                }
            });
        record(
            &mut self.controls,
            "profile",
            ui,
            &response.response,
            profile_choices,
        );
        if before != self.settings.active_id {
            self.snapshot.model = None;
            self.snapshot.estimate = None;
            actions.push(Action::Analyze);
        }
        let Some(p) = self
            .settings
            .models
            .iter_mut()
            .find(|p| p.id == self.settings.active_id)
        else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut p.name);
            ui.label("Model ID");
            ui.text_edit_singleline(&mut p.alias);
        });
        ui.label(&p.path);
        if let Some(model) = &self.snapshot.model {
            self.snapshot.estimate = Some(memory::calculate(
                model,
                p,
                &self.snapshot.hardware,
                &self.snapshot.backend,
            ));
        }
        if let Some(m) = &self.snapshot.model {
            ui.label(format!(
                "{} · {} · {:.2} GiB · {} layers · native context {}",
                m.architecture,
                m.quantization,
                m.gib(),
                m.layers,
                m.native_context
            ));
            ui.label(format!("MTP: {} · {}", m.mtp, m.mtp_evidence));
        }
        if let Some(e) = &self.snapshot.estimate {
            ui.group(|ui| {
                ui.label(format!(
                    "{} · VRAM {:.1} GiB · RAM {:.1} GiB · headroom {:.1} GiB",
                    e.state, e.vram, e.ram, e.headroom
                ));
                ui.label(format!(
                    "Suggested context: {}{}",
                    e.recommended,
                    if e.approximate {
                        " (estimate; confirm with actual allocation)"
                    } else {
                        ""
                    }
                ));
            });
        }
        ui.horizontal_wrapped(|ui| {
            let active = self.snapshot.runtime.pid.is_some();
            if ui
                .add_enabled(
                    !self.snapshot.busy && !active,
                    egui::Button::new("Start model"),
                )
                .clicked()
            {
                actions.push(Action::Start(false, false));
            }
            if ui
                .add_enabled(!self.snapshot.busy && active, egui::Button::new("Stop"))
                .clicked()
            {
                actions.push(Action::Stop);
            }
            if ui
                .add_enabled(
                    !self.snapshot.busy && active,
                    egui::Button::new("Apply & restart"),
                )
                .clicked()
            {
                actions.push(Action::Start(false, true));
            }
            if ui.button("Save profile").clicked() {
                actions.push(Action::Save);
                actions.push(Action::Analyze);
            }
            if ui.button("Auto optimize").clicked() {
                actions.push(Action::Optimize);
            }
            if ui.button("Safe settings").clicked() {
                actions.push(Action::Safe);
            }
            if ui
                .add_enabled(
                    p.known_good.is_some(),
                    egui::Button::new("Restore imported preset"),
                )
                .clicked()
                && let Some(preset) = p
                    .known_good
                    .as_ref()
                    .and_then(serde_json::Value::as_object)
                    .cloned()
            {
                for (key, value) in preset {
                    p.options.insert(key, value);
                }
                p.acceleration = if p.boolean("MtpEnabled") { "On" } else { "Off" }.into();
                self.message =
                    "Imported preset restored in the editor. Save or Start to apply it.".into();
            }
        });
        ui.separator();
        egui::Grid::new("profile-settings")
            .num_columns(2)
            .spacing([22., 10.])
            .show(ui, |ui| {
                row_combo(
                    ui,
                    &mut self.controls,
                    "Runtime",
                    &mut p.runtime_id,
                    &[BUNDLED, EXPERIMENTAL],
                );
                row_combo(
                    ui,
                    &mut self.controls,
                    "Backend",
                    &mut self.settings.backend,
                    &["Auto", "CUDA", "Vulkan", "CPU"],
                );
                let max = self
                    .snapshot
                    .model
                    .as_ref()
                    .map(|m| {
                        if m.native_context > 0 {
                            m.native_context.clamp(256, 1048576) as i64
                        } else {
                            262144
                        }
                    })
                    .unwrap_or(262144);
                row_integer(
                    ui,
                    &mut self.controls,
                    p,
                    "ContextSize",
                    "Context size",
                    256,
                    max,
                    true,
                );
                for key in ["CacheK", "CacheV"] {
                    let mut value = p.text(key);
                    let old = value.clone();
                    row_combo(ui, &mut self.controls, key, &mut value, CACHE_TYPES);
                    if old != value {
                        p.set_cache(key, &value);
                    }
                    ui.label(format!("{key} slider"));
                    let mut index = CACHE_TYPES
                        .iter()
                        .position(|c| *c == p.text(key))
                        .unwrap_or(1) as i64;
                    let r = ui.add(
                        egui::Slider::new(&mut index, 0..=CACHE_TYPES.len() as i64 - 1)
                            .show_value(false)
                            .step_by(1.),
                    );
                    if r.changed() {
                        p.set_cache(key, CACHE_TYPES[index as usize]);
                    }
                    record(
                        &mut self.controls,
                        &format!("{key}Slider"),
                        ui,
                        &r,
                        BTreeMap::new(),
                    );
                    ui.end_row();
                }
                row_combo(
                    ui,
                    &mut self.controls,
                    "Memory safety",
                    &mut p.memory_safety,
                    POLICIES,
                );
                if p.memory_safety == "Custom" {
                    ui.label("VRAM reserve GiB");
                    ui.add(
                        egui::DragValue::new(&mut p.custom_vram_reserve_gi_b).range(0.0..=128.0),
                    );
                    ui.end_row();
                    ui.label("RAM reserve GiB");
                    ui.add(
                        egui::DragValue::new(&mut p.custom_ram_reserve_gi_b).range(0.0..=1024.0),
                    );
                    ui.end_row();
                    row_combo(
                        ui,
                        &mut self.controls,
                        "Over budget action",
                        &mut p.custom_over_budget_action,
                        &["Warn", "Confirm", "Block"],
                    );
                }
                row_combo(
                    ui,
                    &mut self.controls,
                    "MTP",
                    &mut p.acceleration,
                    &["Auto", "Off", "On", "Force MTP (Experimental)"],
                );
                row_combo(ui, &mut self.controls, "N-gram", &mut p.ngram, NGRAMS);
                if self.page == 1 {
                    ui.label("GPU layers");
                    let mut layers = p.text("GpuLayers");
                    if ui.text_edit_singleline(&mut layers).changed() {
                        p.set("GpuLayers", layers);
                    }
                    ui.end_row();
                    row_bool(ui, p, "FlashAttention", "Flash Attention");
                    row_bool(ui, p, "CpuMoe", "CPU MoE placement");
                    row_integer(
                        ui,
                        &mut self.controls,
                        p,
                        "CpuMoeLayers",
                        "CPU expert layers",
                        0,
                        self.snapshot
                            .model
                            .as_ref()
                            .map(|m| m.layers as i64)
                            .unwrap_or(256),
                        false,
                    );
                    row_bool(ui, p, "MoeCacheEnabled", "MoE cache");
                    for (key, label, min, max) in [
                        ("Threads", "Threads", 1, 256),
                        ("ThreadsBatch", "Batch threads", 1, 256),
                        ("BatchSize", "Batch size", 1, 65536),
                        ("UBatchSize", "UBatch size", 1, 65536),
                        ("ParallelSlots", "Parallel slots", 1, 64),
                        ("PromptCacheMiB", "Prompt cache MiB", 0, 16384),
                        ("WorkingSetLimitGiB", "Hybrid working set GiB", 1, 1024),
                        ("MtpDraftMax", "MTP draft maximum", 1, 64),
                        ("MaxOutputTokens", "Output tokens", 128, 1048576),
                    ] {
                        row_integer(ui, &mut self.controls, p, key, label, min, max, false);
                    }
                    ui.label("MTP minimum probability");
                    let mut v = p.number("MtpDraftPMin");
                    if ui.add(egui::Slider::new(&mut v, 0.0..=1.0)).changed() {
                        p.set("MtpDraftPMin", v);
                    }
                    ui.end_row();
                    let mut thinking = p.boolean("Thinking");
                    ui.label("Thinking");
                    if ui.checkbox(&mut thinking, "").changed() {
                        p.set_thinking(thinking);
                    }
                    ui.end_row();
                    row_bool(ui, p, "PreserveThinking", "Preserve thinking");
                    let mut effort = p.text("ReasoningEffort");
                    row_combo(
                        ui,
                        &mut self.controls,
                        "Reasoning effort",
                        &mut effort,
                        &["low", "medium", "high"],
                    );
                    p.set("ReasoningEffort", effort);
                    for (key, label, min, max) in [
                        ("Temperature", "Temperature", 0., 2.),
                        ("TopP", "Top P", 0., 1.),
                        ("TopK", "Top K", 0., 200.),
                        ("MinP", "Min P", 0., 1.),
                        ("PresencePenalty", "Presence penalty", -2., 2.),
                        ("RepeatPenalty", "Repeat penalty", 0., 2.),
                    ] {
                        ui.label(label);
                        let mut v = p.number(key);
                        if ui.add(egui::Slider::new(&mut v, min..=max)).changed() {
                            if key == "TopK" {
                                p.set(key, v.round() as i64);
                            } else {
                                p.set(key, v);
                            }
                        }
                        ui.end_row();
                    }
                    for (key, label) in [
                        ("draft", "MTP draft head"),
                        ("Mmproj", "Vision projector"),
                        ("ChatTemplate", "Chat template"),
                    ] {
                        ui.label(label);
                        ui.horizontal(|ui| {
                            let mut path = if key == "draft" {
                                p.draft_model.clone()
                            } else {
                                p.text(key)
                            };
                            if ui.text_edit_singleline(&mut path).changed() {
                                if key == "draft" {
                                    p.draft_model = path;
                                } else {
                                    p.set(key, path);
                                }
                            }
                            if ui.button("Browse…").clicked() {
                                actions.push(Action::SelectFile(key));
                            }
                        });
                        ui.end_row();
                    }
                    ui.label("Custom sampling flags");
                    ui.text_edit_singleline(&mut p.custom_arguments);
                    ui.end_row();
                    if self.settings.show_turbo_quant_controls {
                        ui.label("Enable TurboQuant");
                        ui.checkbox(&mut p.turbo_quant_enabled, "");
                        ui.end_row();
                        row_combo(
                            ui,
                            &mut self.controls,
                            "TurboQuant preset",
                            &mut p.turbo_quant_preset,
                            &["Quality-first", "Balanced", "Memory saver", "Custom"],
                        );
                        if p.turbo_quant_preset == "Custom" {
                            row_combo(
                                ui,
                                &mut self.controls,
                                "TurboQuant K",
                                &mut p.turbo_quant_k,
                                &["Q8_0", "Turbo4", "Turbo3"],
                            );
                            row_combo(
                                ui,
                                &mut self.controls,
                                "TurboQuant V",
                                &mut p.turbo_quant_v,
                                &["Q8_0", "Turbo4", "Turbo3"],
                            );
                        }
                    }
                }
            });
        if self.page == 1 {
            ui.label("Changing settings takes effect at the next start or Apply & restart. MTP and n-gram modes are checked against the selected engine's help. Future model architectures need runtime support.");
        }
    }
    fn network(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.heading("Local API and Qwen Code");
        ui.label(format!("http://127.0.0.1:{}/v1", self.settings.port));
        ui.horizontal(|ui| {
            ui.label("Port");
            let mut port = self.settings.port as u32;
            if ui
                .add(egui::DragValue::new(&mut port).range(1024..=65535))
                .changed()
            {
                self.settings.port = port as u16;
            }
        });
        ui.checkbox(
            &mut self.settings.lan,
            "Allow LAN access (requires API key)",
        );
        ui.horizontal(|ui| {
            ui.label("API key");
            ui.add(
                egui::TextEdit::singleline(&mut self.settings.api_key)
                    .password(!self.show_key)
                    .desired_width(390.),
            );
            ui.checkbox(&mut self.show_key, "Show");
            if ui.button("Copy key").clicked() {
                ui.ctx().copy_text(self.settings.api_key.clone());
            }
            if ui.button("New key").clicked() {
                self.settings.api_key = crate::config::new_key();
            }
        });
        if ui.button("Save connection settings").clicked() {
            actions.push(Action::Save);
        }
        if ui
            .add_enabled(
                self.settings.lan,
                egui::Button::new("Allow local subnet in Windows Firewall…"),
            )
            .clicked()
        {
            actions.push(Action::Firewall);
        }
        ui.separator();
        ui.label("Qwen Code uses the verified running model. Save and restart after making changes, then add it below.");
        ui.horizontal(|ui| {
            if ui.button("Copy running model ID").clicked() {
                ui.ctx()
                    .copy_text(self.snapshot.runtime.live.model_id.clone());
            }
            if ui
                .add_enabled(
                    self.snapshot.runtime.state == "Running" && !self.snapshot.busy,
                    egui::Button::new("Add running model to Qwen Code"),
                )
                .clicked()
            {
                actions.push(Action::Qwen);
            }
        });
        for (key, label, value) in [
            (
                "common",
                "Qwen compatibility script",
                &mut self.settings.legacy_common,
            ),
            (
                "qwen",
                "Qwen settings file",
                &mut self.settings.legacy_settings,
            ),
            (
                "desktop",
                "Qwen Desktop path",
                &mut self.settings.legacy_desktop,
            ),
        ] {
            ui.label(label);
            ui.horizontal(|ui| {
                ui.text_edit_singleline(value);
                if ui.button("Browse…").clicked() {
                    actions.push(Action::SelectFile(key));
                }
            });
        }
        ui.separator();
        egui::Grid::new("appearance").num_columns(2).show(ui, |ui| {
            row_combo(
                ui,
                &mut self.controls,
                "Theme",
                &mut self.settings.theme,
                &["Dark", "Light", "Midnight"],
            );
            row_combo(
                ui,
                &mut self.controls,
                "Default memory safety",
                &mut self.settings.default_memory_safety,
                POLICIES,
            );
        });
        ui.checkbox(
            &mut self.settings.show_turbo_quant_controls,
            "Show experimental TurboQuant controls",
        );
        ui.label("Sharing the installer transfers application files only. Profiles, model paths, network preferences, and API keys stay in this device's settings directory.");
    }
    fn about(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        ui.label(format!(
            "CPU: {} · {} physical cores",
            self.snapshot.hardware.cpu, self.snapshot.hardware.cores
        ));
        ui.label(format!(
            "RAM: {:.1} GiB total · {:.1} GiB available",
            self.snapshot.hardware.ram_gib, self.snapshot.hardware.available_ram_gib
        ));
        for g in &self.snapshot.hardware.gpus {
            ui.label(format!(
                "{} · {:.1} GiB free{}",
                g.name,
                g.available_gib,
                if g.estimated { " (estimated)" } else { "" }
            ));
        }
        ui.label(format!("Resolved backend: {}", self.snapshot.backend));
        ui.label(&self.snapshot.engine_version);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Check llama.cpp updates").clicked() {
                actions.push(Action::CheckUpdate);
            }
            if ui
                .add_enabled(
                    self.snapshot.release.is_some() && !self.snapshot.busy,
                    egui::Button::new("Install checked update…"),
                )
                .clicked()
            {
                self.confirm_update = true;
            }
            if ui.button("Stage offline runtime bundle…").clicked() {
                actions.push(Action::Stage);
            }
            if ui
                .add_enabled(
                    self.snapshot.can_rollback && !self.snapshot.busy,
                    egui::Button::new("Rollback engine"),
                )
                .clicked()
            {
                actions.push(Action::Rollback);
            }
        });
        ui.label("Downloads come from the official ggml-org/llama.cpp GitHub releases and require SHA-256 release digests. Experimental runtime stays separate.");
        if ui.button("Create desktop shortcut").clicked() {
            actions.push(Action::Shortcut);
        }
        ui.hyperlink_to(
            "llama.cpp upstream",
            "https://github.com/ggml-org/llama.cpp",
        );
        ui.label("MIT · Native Rust desktop app. Models and inference remain in llama.cpp.");
    }
}
fn record(
    controls: &mut BTreeMap<String, Control>,
    id: &str,
    ui: &egui::Ui,
    r: &Response,
    choices: BTreeMap<String, Rect>,
) {
    controls.insert(
        id.into(),
        Control {
            id: r.id,
            rect: r.rect,
            hovered: r.hovered(),
            fill: ui.style().interact(r).weak_bg_fill,
            choices,
        },
    );
}
pub fn row_combo(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    id: &str,
    value: &mut String,
    items: &[&str],
) {
    ui.label(id);
    let mut choices = BTreeMap::new();
    let r = egui::ComboBox::from_id_salt(id)
        .selected_text(value.as_str())
        .width(250.)
        .show_ui(ui, |ui| {
            for &item in items {
                let r = ui.selectable_value(value, item.into(), item);
                choices.insert(item.into(), r.rect);
            }
        });
    record(controls, id, ui, &r.response, choices);
    ui.end_row();
}
// Explicit widget context and bounds keep call sites readable.
#[allow(clippy::too_many_arguments)]
fn row_integer(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    p: &mut Profile,
    key: &str,
    label: &str,
    min: i64,
    max: i64,
    log: bool,
) {
    ui.label(label);
    let mut value = p.int(key);
    let r = ui.add(egui::Slider::new(&mut value, min..=max).logarithmic(log));
    if r.changed() {
        p.set(key, value);
    }
    record(controls, key, ui, &r, BTreeMap::new());
    ui.end_row();
}
fn row_bool(ui: &mut egui::Ui, p: &mut Profile, key: &str, label: &str) {
    ui.label(label);
    let mut value = p.boolean(key);
    if ui.checkbox(&mut value, "").changed() {
        p.set(key, value);
    }
    ui.end_row();
}
fn save_user(store: &mut ConfigStore, mut settings: Settings) -> anyhow::Result<()> {
    settings.detached_server = store.value.detached_server.clone();
    settings.startup_recovery = store.value.startup_recovery.clone();
    settings.startup_failed = store.value.startup_failed;
    let previous = std::mem::replace(&mut store.value, settings);
    if let Err(error) = store.save() {
        store.value = previous;
        return Err(error);
    }
    Ok(())
}
fn analyze(store: &ConfigStore, engines: &Engines, snap: &mut Snapshot) -> anyhow::Result<()> {
    snap.hardware = hardware::detect();
    let p = store
        .value
        .models
        .iter()
        .find(|p| p.id == store.value.active_id);
    snap.model = if let Some(p) = p {
        Some(gguf::inspect(Path::new(&p.path))?)
    } else {
        None
    };
    snap.backend = engines.resolve(&store.value.backend, &snap.hardware, p)?;
    let probe = engines.probe(&snap.backend, p)?;
    snap.engine_version = probe.version.trim().into();
    snap.can_rollback = engines.can_rollback();
    snap.estimate = p
        .zip(snap.model.as_ref())
        .map(|(p, m)| memory::calculate(m, p, &snap.hardware, &snap.backend));
    Ok(())
}
struct Controller {
    store: ConfigStore,
    engines: Engines,
    runtime: Runtime,
    snapshot: Snapshot,
}
impl Controller {
    fn execute(
        &mut self,
        action: Action,
        settings: Settings,
        path: Option<PathBuf>,
    ) -> anyhow::Result<()> {
        save_user(&mut self.store, settings)?;
        match action {
            Action::Save => {
                self.snapshot.message =
                    "Settings saved. Restart to apply changes to the running server.".into()
            }
            Action::Analyze => self.analyze()?,
            Action::Add => {
                let path = path
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("No model selected"))?;
                let metadata = gguf::inspect(path)?;
                let mut profile = Profile {
                    path: path.to_string_lossy().into(),
                    name: if metadata.name.is_empty() {
                        path.file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into()
                    } else {
                        metadata.name.clone()
                    },
                    memory_safety: self.store.value.default_memory_safety.clone(),
                    ..Default::default()
                };
                profile.alias = format!("model-{}", &profile.id[..8]);
                profile.set("NativeContextLimit", metadata.native_context);
                if metadata.architecture.eq_ignore_ascii_case("qwen4exp") {
                    profile.runtime_id = EXPERIMENTAL.into();
                }
                self.store.value.active_id = profile.id.clone();
                self.store.value.models.push(profile);
                self.store.save()?;
                self.analyze()?;
                self.snapshot.message = "Model profile added".into();
            }
            Action::Import => {
                anyhow::ensure!(
                    !self.runtime.active(),
                    "Stop the server before importing settings"
                );
                self.store.import(
                    path.as_ref()
                        .ok_or_else(|| anyhow::anyhow!("No import selected"))?,
                )?;
                self.analyze()?;
                self.snapshot.message = self.store.notice.clone();
            }
            Action::Optimize | Action::Safe => {
                self.analyze()?;
                let profile = self
                    .store
                    .value
                    .models
                    .iter_mut()
                    .find(|p| p.id == self.store.value.active_id)
                    .ok_or_else(|| anyhow::anyhow!("Select a model first"))?;
                if matches!(action, Action::Safe) {
                    profile.turbo_quant_enabled = false;
                    profile.acceleration = "Off".into();
                    profile.ngram = "Off".into();
                    profile.set("ContextSize", 4096);
                    profile.set("BatchSize", 512);
                    profile.set("UBatchSize", 128);
                    profile.set_cache("CacheK", "F16");
                    profile.set_cache("CacheV", "F16");
                    profile.set("CpuMoe", false);
                    profile.set("GpuLayers", "0");
                    self.snapshot.message = "Safe CPU settings saved. Start to apply them.".into();
                } else {
                    let model = self
                        .snapshot
                        .model
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("Model metadata missing"))?;
                    self.snapshot.message = if memory::optimize(profile, model, &self.snapshot.hardware, &self.snapshot.backend) {
                        "Optimized profile saved; start or restart to apply"
                    } else {
                        "No validated placement recipe for this architecture. Your settings were preserved."
                    }.into();
                }
                self.store.save()?;
                self.analyze()?;
            }
            Action::Start(confirmed, restart) => {
                self.analyze()?;
                let estimate = self
                    .snapshot
                    .estimate
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("Select a model first"))?;
                anyhow::ensure!(
                    estimate.admission != Admission::Block,
                    "Strict memory policy blocks this estimate. Reduce context/offload or change the policy explicitly."
                );
                anyhow::ensure!(
                    estimate.admission != Admission::Confirm || confirmed,
                    "Memory confirmation required"
                );
                let profile = self
                    .store
                    .value
                    .models
                    .iter()
                    .find(|p| p.id == self.store.value.active_id)
                    .unwrap()
                    .clone();
                let model = self.snapshot.model.as_ref().unwrap();
                let probe = self.engines.probe(&self.snapshot.backend, Some(&profile))?;
                crate::arguments::build(
                    &profile,
                    &self.store.value,
                    model,
                    &self.snapshot.backend,
                    &probe.help,
                )?;
                if restart {
                    self.runtime.stop(&mut self.store)?;
                }
                self.runtime.start(
                    &mut self.store,
                    &profile,
                    model,
                    &self.snapshot.backend,
                    &self.engines,
                    &probe,
                )?;
                self.snapshot.message = "Loading selected model in background…".into();
            }
            Action::Stop => {
                self.runtime.stop(&mut self.store)?;
                self.snapshot.message = "Stopped".into();
            }
            Action::Stage => {
                anyhow::ensure!(
                    !self.runtime.active(),
                    "Stop the server before changing engines"
                );
                self.engines.stage(
                    path.as_ref()
                        .ok_or_else(|| anyhow::anyhow!("No bundle selected"))?,
                    &self.snapshot.backend,
                )?;
                self.analyze()?;
                self.snapshot.message = "Verified engine bundle staged".into();
            }
            Action::Rollback => {
                anyhow::ensure!(
                    !self.runtime.active(),
                    "Stop the server before changing engines"
                );
                self.engines.rollback(&self.snapshot.backend)?;
                self.analyze()?;
                self.snapshot.message = "Restored previous engine".into();
            }
            Action::CheckUpdate => {
                self.snapshot.release = Some(self.engines.check_update()?);
                self.snapshot.message = format!(
                    "Checked official release {}",
                    self.snapshot.release.as_ref().unwrap().tag
                );
            }
            Action::InstallUpdate => {
                anyhow::ensure!(
                    !self.runtime.active(),
                    "Stop the server before installing an engine update"
                );
                self.engines.install_update(
                    self.snapshot
                        .release
                        .as_ref()
                        .ok_or_else(|| anyhow::anyhow!("Check updates first"))?,
                    &self.snapshot.backend,
                )?;
                self.analyze()?;
                self.snapshot.release = None;
                self.snapshot.message = "Verified engine update installed".into();
            }
            Action::Qwen => {
                anyhow::ensure!(
                    self.runtime.status.state == "Running",
                    "Start the model before adding it to Qwen Code"
                );
                let profile = self
                    .store
                    .value
                    .models
                    .iter()
                    .find(|p| p.id == self.store.value.active_id)
                    .ok_or_else(|| anyhow::anyhow!("Select a model"))?;
                let live_profile = self.runtime.status.profile.as_ref().unwrap();
                let live_settings = self.runtime.live_settings().unwrap();
                anyhow::ensure!(
                    serde_json::to_value(profile)? == serde_json::to_value(live_profile)?
                        && self.store.value.port == live_settings.port
                        && self.store.value.api_key == live_settings.api_key
                        && self.store.value.lan == live_settings.lan,
                    "Save and restart to apply changed settings before Qwen synchronization"
                );
                let profile = profile.clone();
                let engine = self
                    .engines
                    .executable(&self.snapshot.backend, Some(&profile));
                crate::integration::sync_qwen(
                    &mut self.store,
                    &profile,
                    &engine,
                    &self.runtime.status.live,
                )?;
                self.snapshot.message = "Running model added to Qwen Code".into();
            }
            Action::Shortcut => {
                crate::integration::shortcut()?;
                self.snapshot.message = "Desktop shortcut created".into();
            }
            Action::Firewall => {
                anyhow::ensure!(self.store.value.lan, "Enable LAN explicitly first");
                let profile = self
                    .store
                    .value
                    .models
                    .iter()
                    .find(|p| p.id == self.store.value.active_id);
                crate::integration::request_firewall(
                    &self.engines.executable(&self.snapshot.backend, profile),
                    self.store.value.port,
                )?;
                self.snapshot.message =
                    "Administrator approval requested for the local-subnet firewall rule".into();
            }
            Action::Shutdown => self.runtime.detach(&mut self.store)?,
            _ => {}
        }
        Ok(())
    }
    fn analyze(&mut self) -> anyhow::Result<()> {
        analyze(&self.store, &self.engines, &mut self.snapshot)
    }
    fn send(&mut self, tx: &Sender<Event>) {
        self.snapshot.runtime = self.runtime.status.clone();
        let _ = tx.send(Event::Snapshot(Box::new(self.snapshot.clone())));
    }
}
fn worker(store: ConfigStore, app: PathBuf, rx: Receiver<Command>, tx: Sender<Event>) {
    let mut controller = Controller {
        engines: Engines::new(app, store.root.clone()),
        snapshot: Snapshot {
            message: store.notice.clone(),
            busy: true,
            ..Default::default()
        },
        runtime: Runtime::default(),
        store,
    };
    controller.send(&tx);
    if controller.store.value.startup_failed {
        controller.snapshot.message =
            "Previous startup failed. Open Logs or use Safe settings before retrying.".into();
    }
    if let Err(error) = controller.runtime.reconnect(&mut controller.store) {
        controller.snapshot.message = error.to_string();
    }
    if let Err(error) = controller.analyze() {
        controller.snapshot.message = error.to_string();
    }
    controller.snapshot.busy = false;
    controller.send(&tx);
    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Command::Action(action, settings, path)) => {
                controller.snapshot.busy = true;
                controller.send(&tx);
                let result = controller.execute(action, settings, path);
                match result {
                    Err(error) => {
                        let text = crate::runtime::redact(
                            &error.to_string(),
                            std::slice::from_ref(&controller.store.value.api_key),
                        );
                        if matches!(action, Action::Start(..))
                            && controller.runtime.status.state == "Loading"
                        {
                            let _ = controller.runtime.fail(&mut controller.store, &text);
                        }
                        controller.snapshot.message = text;
                    }
                    Ok(()) => {
                        if matches!(
                            action,
                            Action::Add | Action::Import | Action::Optimize | Action::Safe
                        ) {
                            let _ =
                                tx.send(Event::Settings(Box::new(controller.store.value.clone())));
                        }
                        if matches!(action, Action::Shutdown) {
                            let _ = tx.send(Event::Closed);
                            return;
                        }
                    }
                }
                controller.snapshot.busy = false;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Err(error) = controller.runtime.poll(&mut controller.store) {
                    controller.snapshot.message = error.to_string();
                    let _ = controller
                        .runtime
                        .fail(&mut controller.store, &error.to_string());
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = controller.runtime.detach(&mut controller.store);
                return;
            }
        }
        controller.send(&tx);
    }
}

pub struct NativeApp {
    pub view: View,
    tx: Sender<Command>,
    rx: Receiver<Event>,
    closing: bool,
    closed: bool,
    _instance: crate::platform::Instance,
    last_activity: Instant,
}
impl NativeApp {
    pub fn new(store: ConfigStore, app: PathBuf, instance: crate::platform::Instance) -> Self {
        let view = View::new(store.value.clone());
        let (tx, rx_worker) = mpsc::channel();
        let (tx_worker, rx) = mpsc::channel();
        std::thread::spawn(move || worker(store, app, rx_worker, tx_worker));
        Self {
            view,
            tx,
            rx,
            closing: false,
            closed: false,
            _instance: instance,
            last_activity: Instant::now(),
        }
    }
    fn dispatch(&mut self, action: Action) {
        if let Action::Start(_, restart) = action {
            self.view.confirm_restart = restart;
        }
        let mut path = None;
        match &action {
            Action::Add => {
                path = rfd::FileDialog::new()
                    .add_filter("GGUF", &["gguf"])
                    .pick_file()
            }
            Action::Stage => path = rfd::FileDialog::new().pick_folder(),
            Action::Import => {
                if let Some(selected) = self.view.confirm_import.take() {
                    path = Some(selected);
                } else {
                    self.view.confirm_import = rfd::FileDialog::new()
                        .add_filter("JSON", &["json"])
                        .pick_file();
                    return;
                }
            }
            Action::SelectFile(key) => {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    let value = path.to_string_lossy().into_owned();
                    match *key {
                        "common" => self.view.settings.legacy_common = value,
                        "qwen" => self.view.settings.legacy_settings = value,
                        "desktop" => self.view.settings.legacy_desktop = value,
                        _ => {
                            if let Some(p) = self
                                .view
                                .settings
                                .models
                                .iter_mut()
                                .find(|p| p.id == self.view.settings.active_id)
                            {
                                if *key == "draft" {
                                    p.draft_model = value;
                                } else {
                                    p.set(key, value);
                                }
                            }
                        }
                    }
                }
                return;
            }
            Action::Start(false, restart)
                if self
                    .view
                    .snapshot
                    .estimate
                    .as_ref()
                    .is_some_and(|e| e.admission == Admission::Confirm) =>
            {
                self.view.confirm_memory = true;
                self.view.confirm_restart = *restart;
                return;
            }
            _ => {}
        }
        if matches!(action, Action::Add | Action::Stage) && path.is_none() {
            return;
        }
        let _ = self
            .tx
            .send(Command::Action(action, self.view.settings.clone(), path));
        self.last_activity = Instant::now();
        self.view.snapshot.busy = true;
    }
}
impl eframe::App for NativeApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Snapshot(s) => {
                    self.view.snapshot = *s;
                    if self.view.snapshot.message == "Memory confirmation required" {
                        self.view.confirm_memory = true;
                    }
                    if self.closing && !self.view.snapshot.busy {
                        self.closing = false;
                    }
                }
                Event::Settings(s) => self.view.settings = *s,
                Event::Closed => {
                    self.closed = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closed {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if !self.closing {
                self.closing = true;
                self.dispatch(Action::Shutdown);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(200));
    }
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        for action in self.view.render(ui) {
            self.dispatch(action);
        }
    }
}
