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
    pub lan_address: String,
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
    OpenQwen,
    OpenSettings,
    Licenses,
    SaveReport,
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
    pub dropdown: bool,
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
    pub layout: BTreeMap<String, Rect>,
    pub dirty: bool,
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
            layout: BTreeMap::new(),
            dirty: false,
        }
    }
    pub fn style(&self, ctx: &egui::Context) {
        install_fonts(ctx);
        let light = self.settings.theme == "Light"
            || (self.settings.theme == "System" && ctx.system_theme() == Some(egui::Theme::Light));
        let mut style = egui::Style::default();
        let mut visuals = if light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        let (window, input, border, foreground, secondary) = if light {
            (
                Color32::from_rgb(247, 247, 247),
                Color32::from_rgb(250, 250, 250),
                Color32::from_rgb(196, 196, 196),
                Color32::from_rgb(30, 30, 30),
                Color32::from_rgb(82, 82, 82),
            )
        } else if self.settings.theme == "Midnight" {
            (
                Color32::from_rgb(17, 23, 34),
                Color32::from_rgb(38, 46, 60),
                Color32::from_rgb(71, 84, 104),
                Color32::from_rgb(230, 230, 230),
                Color32::from_rgb(184, 194, 210),
            )
        } else {
            (
                Color32::from_rgb(25, 25, 25),
                Color32::from_rgb(48, 48, 48),
                Color32::from_rgb(76, 76, 76),
                Color32::from_rgb(230, 230, 230),
                Color32::from_rgb(184, 184, 184),
            )
        };
        visuals.panel_fill = window;
        visuals.window_fill = window;
        visuals.extreme_bg_color = input;
        visuals.faint_bg_color = input;
        visuals.override_text_color = Some(foreground);
        visuals.weak_text_color = Some(secondary);
        visuals.window_corner_radius = egui::CornerRadius::ZERO;
        visuals.menu_corner_radius = egui::CornerRadius::ZERO;
        visuals.window_stroke = egui::Stroke::new(1., border);
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = egui::CornerRadius::ZERO;
            widget.bg_fill = input;
            widget.weak_bg_fill = input;
            widget.bg_stroke = egui::Stroke::new(1., border);
            widget.fg_stroke = egui::Stroke::new(1., foreground);
        }
        let hover = if light {
            Color32::from_rgb(220, 235, 247)
        } else {
            Color32::from_rgb(41, 67, 86)
        };
        visuals.widgets.hovered.bg_fill = hover;
        visuals.widgets.hovered.weak_bg_fill = hover;
        visuals.widgets.hovered.bg_stroke.color = ACCENT;
        visuals.widgets.active.bg_fill = Color32::from_rgb(30, 79, 116);
        visuals.widgets.active.weak_bg_fill = visuals.widgets.active.bg_fill;
        visuals.widgets.active.bg_stroke.color = ACCENT;
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = egui::Stroke::new(1., Color32::WHITE);
        visuals.hyperlink_color = ACCENT;
        style.visuals = visuals;
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(13.));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(12.));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, semibold(21.));
        style.spacing.item_spacing = egui::vec2(8., 7.);
        style.spacing.button_padding = egui::vec2(10., 5.);
        style.spacing.interact_size = egui::vec2(24., 24.);
        style.spacing.icon_width = 13.;
        style.spacing.icon_width_inner = 10.;
        style.spacing.icon_spacing = 5.;
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.scroll.bar_width = 8.;
        style.spacing.scroll.bar_inner_margin = 2.;
        let theme = if light {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        };
        ctx.set_style_of(theme, style);
        ctx.set_theme(theme);
    }
    pub fn render(&mut self, root: &mut egui::Ui) -> Vec<Action> {
        if !install_fonts(root.ctx()) {
            root.ctx().request_repaint();
            return Vec::new();
        }
        self.style(root.ctx());
        self.controls.clear();
        self.layout.clear();
        let before = serde_json::to_vec(&self.settings).unwrap_or_default();
        let mut actions = Vec::new();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(root.visuals().panel_fill)
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 14,
                        bottom: 16,
                    }),
            )
            .show(root, |ui| {
                let bounds = ui.max_rect();
                let header = Rect::from_min_size(bounds.min, egui::vec2(bounds.width(), 42.));
                self.layout.insert("header".into(), header);
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(header)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.label(egui::RichText::new("llama.cpp Launcher").font(semibold(21.)));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if button(ui, "Updates", 88.).clicked() {
                                self.page = 4;
                                actions.push(Action::CheckUpdate);
                            }
                            combo(
                                ui,
                                &mut self.controls,
                                "Theme",
                                &mut self.settings.theme,
                                &["Dark", "Light", "System", "Midnight"],
                                104.,
                            );
                        });
                    },
                );
                let hardware = Rect::from_min_size(
                    egui::pos2(bounds.left() + 2., bounds.top() + 46.),
                    egui::vec2(bounds.width() - 4., 20.),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(hardware), |ui| {
                    ui.label(self.hardware_summary());
                });
                let tabs = Rect::from_min_size(
                    egui::pos2(bounds.left() + 4., bounds.top() + 71.),
                    egui::vec2(bounds.width() - 8., 28.),
                );
                self.layout.insert("tabs".into(), tabs);
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(tabs)
                        .layout(egui::Layout::left_to_right(egui::Align::Min)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        for (index, name, width) in [
                            (0, "Model", 76.),
                            (1, "Advanced", 104.),
                            (2, "Network", 92.),
                            (3, "Diagnostics", 120.),
                            (4, "About / Updates", 148.),
                        ] {
                            let r = ui.add_sized(
                                [width, 28.],
                                egui::Button::new(name)
                                    .fill(if self.page == index {
                                        ui.visuals().faint_bg_color
                                    } else {
                                        ui.visuals().panel_fill
                                    })
                                    .stroke(egui::Stroke::NONE),
                            );
                            self.layout.insert(format!("tab-{index}"), r.rect);
                            if self.page == index {
                                ui.painter().line_segment(
                                    [
                                        r.rect.left_bottom() + egui::vec2(4., -1.),
                                        r.rect.right_bottom() + egui::vec2(-4., -1.),
                                    ],
                                    egui::Stroke::new(2., ACCENT),
                                );
                            }
                            if r.clicked() {
                                self.page = index;
                                if index == 4 && self.settings.check_updates_on_open {
                                    actions.push(Action::CheckUpdate);
                                }
                            }
                        }
                    },
                );
                let notice = if !self.message.is_empty() {
                    self.message.clone()
                } else {
                    self.snapshot.message.clone()
                };
                let notice_height = if notice.is_empty() { 0. } else { 20. };
                let footer = Rect::from_min_size(
                    egui::pos2(bounds.left(), bounds.bottom() - 38. - notice_height),
                    egui::vec2(bounds.width(), 38.),
                );
                let body = Rect::from_min_max(
                    egui::pos2(bounds.left() + 4., bounds.top() + 100.),
                    egui::pos2(bounds.right(), footer.top() - 17.),
                );
                self.layout.insert("content".into(), body);
                self.layout.insert("footer".into(), footer);
                ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    let surface = if self.settings.theme == "Light" {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(39, 39, 39)
                    };
                    let frame = egui::Frame::new()
                        .fill(surface)
                        .stroke(ui.visuals().window_stroke)
                        .inner_margin(10);
                    frame.show(ui, |ui| {
                        ui.set_min_size(egui::vec2(body.width() - 22., body.height() - 22.));
                        let inner = ui.max_rect();
                        ui.painter().rect_filled(inner, 0., ui.visuals().panel_fill);
                        if self.page == 3 {
                            self.diagnostics(ui, &mut actions);
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt(("content", self.page))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    egui::Frame::NONE
                                        .inner_margin(egui::Margin {
                                            left: 3,
                                            right: 9,
                                            top: 1,
                                            bottom: 8,
                                        })
                                        .show(ui, |ui| {
                                            ui.add_enabled_ui(!self.snapshot.busy, |ui| match self
                                                .page
                                            {
                                                0 => self.model_page(ui, &mut actions),
                                                1 => self.advanced(ui, &mut actions),
                                                2 => self.network(ui, &mut actions),
                                                _ => self.about(ui, &mut actions),
                                            });
                                        });
                                });
                        }
                    });
                });
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(footer)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        let active = self.snapshot.runtime.pid.is_some();
                        let selected = self
                            .settings
                            .models
                            .iter()
                            .any(|p| p.id == self.settings.active_id);
                        for (label, width, enabled, action) in [
                            (
                                "Start",
                                66.,
                                selected && !active,
                                Action::Start(false, false),
                            ),
                            (
                                "Restart",
                                82.,
                                selected && active,
                                Action::Start(false, true),
                            ),
                            ("Stop / Unload", 122., active, Action::Stop),
                            ("Save", 66., self.dirty, Action::Save),
                        ] {
                            let b = egui::Button::new(label).fill(if label == "Start" {
                                ACCENT
                            } else {
                                ui.visuals().widgets.inactive.bg_fill
                            });
                            let r = ui
                                .add_enabled_ui(!self.snapshot.busy && enabled, |ui| {
                                    ui.add_sized([width, 38.], b)
                                })
                                .inner;
                            self.layout.insert(format!("footer-{label}"), r.rect);
                            if r.clicked() {
                                actions.push(action);
                                if matches!(action, Action::Save) {
                                    actions.push(Action::Analyze);
                                    self.dirty = false;
                                }
                            }
                        }
                        ui.label(&self.snapshot.runtime.state);
                        if self.snapshot.busy {
                            ui.spinner();
                        }
                    },
                );
                if !notice.is_empty() {
                    let region = Rect::from_min_size(
                        egui::pos2(bounds.left(), footer.bottom() + 2.),
                        egui::vec2(bounds.width(), 18.),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(region), |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(notice).size(12.)).truncate())
                            .on_hover_text(&self.snapshot.runtime.message);
                    });
                }
            });
        if before != serde_json::to_vec(&self.settings).unwrap_or_default() {
            self.dirty = true;
        }
        if actions
            .iter()
            .any(|a| matches!(a, Action::Save | Action::Start(..)))
        {
            self.dirty = false;
        }
        self.modals(root, &mut actions);
        actions
    }
    fn hardware_summary(&self) -> String {
        let h = &self.snapshot.hardware;
        if h.cores == 0 {
            return "Detecting hardware…".into();
        }
        let gpu = h
            .gpus
            .first()
            .map(|g| {
                format!(
                    " · {} · {:.1} GB dedicated VRAM ({:.1} available)",
                    g.name, g.total_gib, g.available_gib
                )
            })
            .unwrap_or_default();
        format!(
            "{}{} · {}C/{}T · {:.0} GB RAM ({:.0} available)",
            self.snapshot.backend,
            gpu,
            h.cores,
            h.threads.max(h.cores),
            h.ram_gib,
            h.available_ram_gib
        )
    }
    fn model_page(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let items = self
            .settings
            .models
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect::<Vec<_>>();
        let old = self.settings.active_id.clone();
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 172.).max(160.);
            let choices = items
                .iter()
                .map(|(id, name)| (id.as_str(), name.as_str()))
                .collect::<Vec<_>>();
            combo_labels(
                ui,
                &mut self.controls,
                "profile",
                &mut self.settings.active_id,
                &choices,
                width,
                "Add a GGUF to begin",
            );
            if button(ui, "Add", 64.).clicked() {
                actions.push(Action::Add);
            }
            if ui
                .add_enabled_ui(!items.is_empty(), |ui| button(ui, "Remove", 86.))
                .inner
                .clicked()
            {
                self.confirm_remove = true;
            }
        });
        if old != self.settings.active_id {
            self.snapshot.model = None;
            self.snapshot.estimate = None;
            actions.push(Action::Analyze);
        }
        if self.settings.models.is_empty() {
            ui.add_space(8.);
            ui.label("Add a GGUF to begin. Importing profiles from another installation is an explicit action.");
            if button(ui, "Import profiles…", 154.).clicked() {
                actions.push(Action::Import);
            }
            return;
        }
        let Some(index) = self
            .settings
            .models
            .iter()
            .position(|p| p.id == self.settings.active_id)
        else {
            return;
        };
        if let Some(m) = &self.snapshot.model {
            self.snapshot.estimate = Some(memory::calculate(
                m,
                &self.settings.models[index],
                &self.snapshot.hardware,
                &self.snapshot.backend,
            ));
            secondary(
                ui,
                format!(
                    "{} · {:.2}B · {} · {:.1} GB",
                    m.architecture,
                    m.parameters as f64 / 1e9,
                    m.quantization,
                    m.gib()
                ),
            );
        } else {
            secondary(ui, "Inspecting model metadata…");
        }
        let max = self
            .snapshot
            .model
            .as_ref()
            .map(|m| m.native_context.clamp(256, 1048576) as i64)
            .filter(|m| *m > 256)
            .unwrap_or(262144);
        let p = &mut self.settings.models[index];
        let width = ui.available_width();
        if width >= 700. {
            let left = (width - 16.) * 0.52;
            let right = width - 16. - left;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(left, 0.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(left);
                        self.layout.insert(
                            "context-column".into(),
                            Rect::from_min_size(ui.cursor().min, egui::vec2(left, 230.)),
                        );
                        context_controls(
                            ui,
                            &mut self.controls,
                            p,
                            max,
                            self.settings.show_turbo_quant_controls,
                        );
                    },
                );
                ui.add_space(8.);
                ui.allocate_ui_with_layout(
                    egui::vec2(right, 0.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(right);
                        self.layout.insert(
                            "performance-column".into(),
                            Rect::from_min_size(ui.cursor().min, egui::vec2(right, 230.)),
                        );
                        performance_controls(ui, &mut self.controls, p);
                    },
                );
            });
        } else {
            context_controls(
                ui,
                &mut self.controls,
                p,
                max,
                self.settings.show_turbo_quant_controls,
            );
            ui.add_space(8.);
            performance_controls(ui, &mut self.controls, p);
        }
        ui.add_space(9.);
        let native = self
            .snapshot
            .model
            .as_ref()
            .map(|m| m.native_context)
            .unwrap_or(max as u64);
        let recommendation = self
            .snapshot
            .estimate
            .as_ref()
            .map(|e| format!(" · memory recommendation ~{}", commas(e.recommended)))
            .unwrap_or_default();
        secondary(
            ui,
            format!(
                "Context {}{} · native limit {}. Exact values are preserved; advice never changes them automatically.",
                commas(p.int("ContextSize")),
                recommendation,
                commas(native as i64)
            ),
        );
        if let Some(e) = &self.snapshot.estimate {
            let color = if e.over {
                Color32::from_rgb(238, 193, 79)
            } else {
                Color32::from_rgb(113, 205, 132)
            };
            ui.colored_label(
                color,
                format!(
                    "{} · estimate {} · {} · VRAM {:.1} GB · RAM {:.1} GB",
                    e.state,
                    if e.approximate {
                        "approximate"
                    } else {
                        "measured layout"
                    },
                    p.memory_safety,
                    e.vram,
                    e.ram
                ),
            );
            ui.colored_label(color,format!("Available headroom: {:.1} GB. Memory policy reserves are included in this estimate.",e.headroom));
        }
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Auto Optimize", 123.).clicked() {
                actions.push(Action::Optimize);
            }
            if ui
                .add_enabled_ui(p.known_good.is_some(), |ui| {
                    button(ui, "Restore imported preset", 184.)
                })
                .inner
                .clicked()
                && let Some(preset) = p
                    .known_good
                    .as_ref()
                    .and_then(serde_json::Value::as_object)
                    .cloned()
            {
                for (k, v) in preset {
                    p.options.insert(k, v);
                }
                p.acceleration = if p.boolean("MtpEnabled") { "On" } else { "Off" }.into();
                self.dirty = true;
            }
            secondary(
                ui,
                format!("Acceleration: MTP {} · N-gram {}", p.acceleration, p.ngram),
            );
            if ui.link("Acceleration settings").clicked() {
                self.page = 1;
            }
        });
        ui.collapsing("Compatibility check: expand for evidence",|ui| {
            if let Some(m)=&self.snapshot.model {ui.label(format!("MTP: {} · {}",m.mtp,m.mtp_evidence));ui.label(format!("Architecture {} · {} layers · {} shard(s)",m.architecture,m.layers,m.shards));}
            ui.label("Model architecture, runtime capabilities and actual allocation determine compatibility.");
        });
    }
    fn advanced(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(p) = self
            .settings
            .models
            .iter_mut()
            .find(|p| p.id == self.settings.active_id)
        else {
            ui.label("Add or select a model on the Model tab first.");
            return;
        };
        section(ui, "Speculative acceleration");
        labelled_combo(
            ui,
            &mut self.controls,
            "MTP",
            &mut p.acceleration,
            &["Auto", "Off", "On", "Force MTP (Experimental)"],
            240.,
            Some(
                "MTP uses a learned prediction head. Auto requires tensor or draft-head evidence; Force is an explicit experiment. MTP and N-gram can be active together.",
            ),
        );
        numeric_row(
            ui,
            &mut self.controls,
            p,
            "MtpDraftMax",
            "MTP draft tokens",
            1.,
            64.,
            0,
            82.,
        );
        numeric_row(
            ui,
            &mut self.controls,
            p,
            "MtpDraftPMin",
            "MTP confidence",
            0.,
            1.,
            2,
            82.,
        );
        path_row(
            ui,
            "Draft-head file",
            &mut p.draft_model,
            Some("Choose an MTP head built for this base model."),
        );
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Browse MTP head", 144.).clicked() {
                actions.push(Action::SelectFile("draft"));
            }
            if button(ui, "Clear MTP head", 133.).clicked() {
                p.draft_model.clear();
            }
        });
        labelled_combo(
            ui,
            &mut self.controls,
            "N-gram",
            &mut p.ngram,
            NGRAMS,
            190.,
            Some(
                "N-gram speculation reuses token patterns. The selected runtime must advertise the chosen mode.",
            ),
        );
        section(ui, "Sampling");
        numeric_row(
            ui,
            &mut self.controls,
            p,
            "Temperature",
            "Temperature",
            0.,
            2.,
            2,
            100.,
        );
        if button(ui, "Use Qwen temperature", 173.).clicked() {
            p.set("Temperature", if p.boolean("Thinking") { 1.0 } else { 0.7 });
        }
        section(ui, "Experimental features");
        ui.horizontal(|ui|{checkbox(ui,&mut self.settings.show_turbo_quant_controls,"Show TurboQuant controls (Experimental)");help(ui,"TurboQuant is an experimental CUDA KV-cache codec; it does not requantize model weights.");});
        section(ui, "Engine & hardware");
        labelled_combo_labels(
            ui,
            &mut self.controls,
            "Runtime",
            "Model runtime",
            &mut p.runtime_id,
            &[
                (BUNDLED, "Bundled llama.cpp"),
                (EXPERIMENTAL, "TurboQuant / Flash-Next (Experimental)"),
            ],
            300.,
            Some("The experimental runtime is separate from ordinary engine updates."),
        );
        secondary(
            ui,
            format!(
                "Runtime: {}",
                if p.runtime_id == EXPERIMENTAL {
                    "TurboQuant / Flash-Next (Experimental)"
                } else {
                    "Bundled"
                }
            ),
        );
        labelled_combo(
            ui,
            &mut self.controls,
            "Backend",
            &mut self.settings.backend,
            &["Auto", "CUDA", "Vulkan", "CPU"],
            150.,
            None,
        );
        bool_field(ui, p, "CpuMoe", "Use hybrid MoE placement");
        numeric_row(
            ui,
            &mut self.controls,
            p,
            "CpuMoeLayers",
            "CPU expert layers",
            0.,
            256.,
            0,
            82.,
        );
        bool_field(ui, p, "MoeCacheEnabled", "Dynamic GPU expert cache");
        numeric_row(
            ui,
            &mut self.controls,
            p,
            "WorkingSetLimitGiB",
            "Hybrid working set GiB",
            1.,
            1024.,
            0,
            100.,
        );
        labelled_combo(
            ui,
            &mut self.controls,
            "Default memory safety",
            &mut self.settings.default_memory_safety,
            POLICIES,
            150.,
            Some(
                "This default applies only to models added in the future; existing profiles are preserved.",
            ),
        );
        secondary(
            ui,
            "Dedicated VRAM is used in the estimate; shared system memory is not counted.",
        );
        for g in &self.snapshot.hardware.gpus {
            secondary(
                ui,
                format!(
                    "{} · {:.1} GB dedicated, {:.1} GB available{}",
                    g.name,
                    g.total_gib,
                    g.available_gib,
                    if g.estimated { " (estimated)" } else { "" }
                ),
            );
        }
        section(ui, "Specialist overrides");
        ui.horizontal_wrapped(|ui| {
            ui.label("GPU layer limit");
            let mut v = p.text("GpuLayers");
            if ui
                .add_sized([100., 24.], egui::TextEdit::singleline(&mut v))
                .changed()
            {
                p.set("GpuLayers", v);
            }
            help(
                ui,
                "ALL or an exact layer count. The Model tab provides common presets.",
            );
        });
        for (key, label, min, max) in [
            ("ThreadsBatch", "Batch threads", 1., 256.),
            ("BatchSize", "Batch", 1., 65536.),
            ("UBatchSize", "UBatch", 1., 65536.),
            ("ParallelSlots", "Parallel slots", 1., 64.),
            ("PromptCacheMiB", "Prompt cache MiB", 0., 16384.),
            ("MaxOutputTokens", "Output tokens", 128., 1048576.),
            ("TopP", "Top P", 0., 1.),
            ("TopK", "Top K", 0., 200.),
            ("MinP", "Min P", 0., 1.),
            ("PresencePenalty", "Presence penalty", -2., 2.),
            ("RepeatPenalty", "Repeat penalty", 0., 2.),
        ] {
            numeric_row(
                ui,
                &mut self.controls,
                p,
                key,
                label,
                min,
                max,
                if matches!(key, "TopP" | "MinP" | "PresencePenalty" | "RepeatPenalty") {
                    2
                } else {
                    0
                },
                100.,
            );
        }
        bool_field(ui, p, "PreserveThinking", "Preserve thinking");
        for (key, label, browse, clear) in [
            (
                "Mmproj",
                "Vision projector",
                "Browse projector",
                "Clear projector",
            ),
            (
                "ChatTemplate",
                "Chat template file",
                "Browse template",
                "Use embedded template",
            ),
        ] {
            let mut v = p.text(key);
            path_row(ui, label, &mut v, None);
            p.set(key, v);
            ui.horizontal_wrapped(|ui| {
                if button(ui, browse, 150.).clicked() {
                    actions.push(Action::SelectFile(key));
                }
                if button(ui, clear, 170.).clicked() {
                    p.set(key, "");
                }
            });
        }
        path_row(
            ui,
            "Custom arguments",
            &mut p.custom_arguments,
            Some("Numeric sampling flags only. Managed flags and duplicate settings are rejected."),
        );
        section(ui, "Profiles & files");
        path_row(ui, "Display name", &mut p.name, None);
        path_row(ui, "Model ID", &mut p.alias, None);
        path_row(
            ui,
            "Default models folder",
            &mut self.settings.models_directory,
            None,
        );
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Choose folder", 130.).clicked() {
                actions.push(Action::SelectFile("models"));
            }
            if button(ui, "Import profiles…", 154.).clicked() {
                actions.push(Action::Import);
            }
            if button(ui, "Safe settings", 122.).clicked() {
                actions.push(Action::Safe);
            }
        });
    }
    fn network(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        section(ui, "Local API & LAN");
        checkbox(
            ui,
            &mut self.settings.lan,
            "Allow connections from the local network",
        );
        labelled_row(ui, "Server port", None, |ui| {
            let mut value = self.settings.port as f64;
            if numeric(ui, &mut value, 1024., 65535., 0, 82.).changed() {
                self.settings.port = value as u16;
            }
        });
        labelled_row(ui, "API key", None, |ui| {
            ui.add_sized(
                [ui.available_width(), 24.],
                egui::TextEdit::singleline(&mut self.settings.api_key).password(!self.show_key),
            );
        });
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            ui.label(format!(
                "Bind: {}:{}",
                if self.settings.lan {
                    "0.0.0.0"
                } else {
                    "127.0.0.1"
                },
                self.settings.port
            ));
            ui.label(format!(
                "Local API: http://127.0.0.1:{}/v1",
                self.settings.port
            ));
            let lan = if self.snapshot.lan_address.is_empty() {
                "local device address"
            } else {
                &self.snapshot.lan_address
            };
            ui.label(format!(
                "LAN API: {}",
                if self.settings.lan {
                    format!("http://{lan}:{}/v1", self.settings.port)
                } else {
                    "disabled".into()
                }
            ));
            ui.label(format!("Server: {}", self.snapshot.runtime.state));
        });
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Copy local URL", 128.).clicked() {
                ui.ctx()
                    .copy_text(format!("http://127.0.0.1:{}/v1", self.settings.port));
            }
            if ui
                .add_enabled_ui(
                    self.settings.lan && !self.snapshot.lan_address.is_empty(),
                    |ui| button(ui, "Copy LAN URL", 124.),
                )
                .inner
                .clicked()
            {
                ui.ctx().copy_text(format!(
                    "http://{}:{}/v1",
                    self.snapshot.lan_address, self.settings.port
                ));
            }
            if button(ui, "Copy API key", 116.).clicked() {
                ui.ctx().copy_text(self.settings.api_key.clone());
            }
            if button(ui, "Copy model ID", 126.).clicked() {
                ui.ctx()
                    .copy_text(self.snapshot.runtime.live.model_id.clone());
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled_ui(self.snapshot.runtime.pid.is_none(), |ui| {
                    button(ui, "Regenerate key", 130.)
                })
                .inner
                .clicked()
            {
                self.settings.api_key = crate::config::new_key();
                self.dirty = true;
            }
            if ui
                .add_enabled_ui(self.settings.lan, |ui| {
                    button(ui, "Apply / repair LAN firewall", 194.)
                })
                .inner
                .clicked()
            {
                actions.push(Action::Firewall);
            }
        });
        ui.label("LAN binds 0.0.0.0 when enabled. Apply / repair requests administrator access only to create the Windows Firewall rule. Local Qwen Code continues using 127.0.0.1. Restart the server to apply network changes.");
        section(ui, "Existing Qwen Code integration");
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled_ui(self.snapshot.runtime.state=="Running",|ui|button(ui,"Sync Qwen Code settings",186.)).inner.on_hover_text("Add the verified running model to Qwen Code using its live model ID and context.").clicked(){actions.push(Action::Qwen);}
            if ui.add_enabled_ui(!self.settings.legacy_desktop.is_empty(),|ui|button(ui,"Open Qwen Code",144.)).inner.clicked(){actions.push(Action::OpenQwen);}
        });
        ui.label("Import leaves Qwen Code files untouched. Sync invokes the original launcher's integration and compatibility repairs for the selected imported profile.");
        ui.collapsing("Qwen integration paths", |ui| {
            for (key, label, v) in [
                (
                    "common",
                    "Compatibility script",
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
                path_row(ui, label, v, None);
                if button(ui, "Browse…", 90.).clicked() {
                    actions.push(Action::SelectFile(key));
                }
            }
        });
    }
    pub fn report(&self) -> String {
        diagnostic_report(&self.settings, &self.snapshot)
    }
    fn diagnostics(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        section(ui, "Runtime logs");
        ui.horizontal(|ui| {
            if button(ui, "Copy report", 108.).clicked() {
                ui.ctx().copy_text(self.report());
            }
            if button(ui, "Save report", 108.).clicked() {
                actions.push(Action::SaveReport);
            }
            help(
                ui,
                "Configured API keys and model/integration paths are redacted from this report.",
            );
        });
        let rect = ui.available_rect_before_wrap();
        egui::Frame::new()
            .fill(ui.visuals().extreme_bg_color)
            .stroke(egui::Stroke::new(1., ui.visuals().text_color()))
            .show(ui, |ui| {
                ui.set_min_size(egui::vec2(rect.width() - 2., rect.height() - 2.));
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut logs = self.snapshot.runtime.logs.clone();
                        ui.add(
                            egui::TextEdit::multiline(&mut logs)
                                .font(egui::TextStyle::Body)
                                .desired_width(f32::INFINITY)
                                .desired_rows(30)
                                .frame(egui::Frame::NONE)
                                .interactive(false),
                        );
                    });
            });
    }
    fn about(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        section(ui, "llama.cpp Launcher");
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            ui.label(format!("Application {} · Rust", crate::VERSION));
            ui.label(format!(
                "llama.cpp version: {}",
                self.snapshot.engine_version
            ));
            ui.label(format!("Backend {}", self.snapshot.backend));
            let runtime = self
                .settings
                .models
                .iter()
                .find(|p| p.id == self.settings.active_id)
                .map(|p| {
                    if p.runtime_id == EXPERIMENTAL {
                        "TurboQuant / Flash-Next (Experimental)"
                    } else {
                        "Bundled"
                    }
                })
                .unwrap_or("Bundled");
            ui.label(format!("Runtime {runtime}"));
        });
        checkbox(
            ui,
            &mut self.settings.check_updates_on_open,
            "Check engine releases when opening About",
        );
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Check for updates", 144.).clicked() {
                actions.push(Action::CheckUpdate);
            }
            if ui
                .add_enabled_ui(self.snapshot.release.is_some(), |ui| {
                    button(ui, "View release notes", 150.)
                })
                .inner
                .clicked()
                && let Some(r) = &self.snapshot.release
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&r.url));
            }
            if ui
                .add_enabled_ui(
                    self.snapshot.release.is_some() && self.snapshot.runtime.pid.is_none(),
                    |ui| button(ui, "Download and install update…", 218.),
                )
                .inner
                .clicked()
            {
                self.confirm_update = true;
            }
            if button(ui, "Install engine bundle…", 169.).clicked() {
                actions.push(Action::Stage);
            }
            if ui
                .add_enabled_ui(self.snapshot.can_rollback, |ui| {
                    button(ui, "Roll back engine", 136.)
                })
                .inner
                .clicked()
            {
                actions.push(Action::Rollback);
            }
        });
        ui.add_space(18.);
        ui.label("The Updates button checks the official llama.cpp Windows x64 builds. Download and installation always require a separate click. The CPU, CUDA and Vulkan files are SHA-256 checked, staged separately, and probed before they become active; the previous engine stays available for rollback. Model files and profile settings are preserved. The experimental TurboQuant / Flash-Next runtime is separate and is not replaced by this update.");
        ui.horizontal_wrapped(|ui| {
            if button(ui, "Third-party licenses", 153.).clicked() {
                actions.push(Action::Licenses);
            }
            if button(ui, "Create desktop shortcut", 188.).clicked() {
                actions.push(Action::Shortcut);
            }
            if button(ui, "Open settings folder", 160.).clicked() {
                actions.push(Action::OpenSettings);
            }
        });
    }
    fn modals(&mut self, root: &mut egui::Ui, actions: &mut Vec<Action>) {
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
    }
}
const ACCENT: Color32 = Color32::from_rgb(0, 120, 212);
pub fn install_fonts(ctx: &egui::Context) -> bool {
    let id = egui::Id::new("launcher-system-fonts");
    if ctx.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        return true;
    }
    ctx.data_mut(|d| d.insert_temp(id, true));
    let mut fonts = egui::FontDefinitions::default();
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:/Windows"));
    for (name, file) in [
        ("Segoe UI", "segoeui.ttf"),
        ("Segoe UI Semibold", "seguisb.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(root.join("Fonts").join(file)) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(bytes).into());
        }
    }
    if fonts.font_data.contains_key("Segoe UI") {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, "Segoe UI".into());
    }
    let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
    if fonts.font_data.contains_key("Segoe UI Semibold") {
        bold.insert(0, "Segoe UI Semibold".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("Semibold".into()), bold);
    ctx.set_fonts(fonts);
    false
}
fn semibold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("Semibold".into()))
}
fn section(ui: &mut egui::Ui, text: &str) {
    ui.add_space(5.);
    ui.label(egui::RichText::new(text).font(semibold(15.)));
}
fn secondary(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(
        egui::RichText::new(text.into())
            .size(12.)
            .color(ui.visuals().weak_text_color()),
    );
}
fn help(ui: &mut egui::Ui, text: &str) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(19., 19.), egui::Sense::hover());
    let color = ui.visuals().text_color();
    ui.painter()
        .circle_stroke(rect.center(), 8., egui::Stroke::new(1., color));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "i",
        egui::FontId::proportional(13.),
        color,
    );
    response.on_hover_text(text);
}
fn checkbox(ui: &mut egui::Ui, value: &mut bool, label: &str) -> Response {
    let r = ui.checkbox(value, label);
    let rect = Rect::from_center_size(
        egui::pos2(r.rect.left() + 6.5, r.rect.center().y),
        egui::vec2(13., 13.),
    );
    let fill = if *value {
        ACCENT
    } else {
        Color32::from_rgb(245, 245, 245)
    };
    ui.painter().rect(
        rect,
        1.,
        fill,
        egui::Stroke::new(
            1.,
            if r.hovered() {
                ACCENT
            } else {
                Color32::from_rgb(145, 145, 145)
            },
        ),
        egui::StrokeKind::Inside,
    );
    if *value {
        ui.painter().add(egui::Shape::line(
            vec![
                rect.left_center() + egui::vec2(2., 0.),
                rect.center() + egui::vec2(-1., 3.),
                rect.right_top() + egui::vec2(-2., 3.),
            ],
            egui::Stroke::new(1., Color32::WHITE),
        ));
    }
    r
}
fn button(ui: &mut egui::Ui, text: &str, width: f32) -> Response {
    ui.add_sized([width, 38.], egui::Button::new(text))
}
fn commas(value: i64) -> String {
    let s = value.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
fn combo(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    id: &str,
    value: &mut String,
    items: &[&str],
    width: f32,
) -> Response {
    let choices = items.iter().map(|s| (*s, *s)).collect::<Vec<_>>();
    combo_labels(ui, controls, id, value, &choices, width, "")
}
fn combo_labels(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    id: &str,
    value: &mut String,
    items: &[(&str, &str)],
    width: f32,
    empty: &str,
) -> Response {
    let label = items
        .iter()
        .find(|(v, _)| *v == value)
        .map(|(_, s)| *s)
        .unwrap_or(if value.is_empty() {
            empty
        } else {
            value.as_str()
        })
        .to_string();
    let mut choices = BTreeMap::new();
    let r = ui
        .add_enabled_ui(true, |ui| {
            ui.spacing_mut().interact_size.y = 26.;
            ui.spacing_mut().button_padding.y = 4.;
            egui::ComboBox::from_id_salt(id)
                .selected_text(label)
                .width(width)
                .height(360.)
                .icon(|ui, rect, visuals, _| {
                    let c = rect.center();
                    ui.painter().add(egui::Shape::line(
                        vec![
                            c + egui::vec2(-3., -1.5),
                            c + egui::vec2(0., 1.5),
                            c + egui::vec2(3., -1.5),
                        ],
                        egui::Stroke::new(1., visuals.fg_stroke.color),
                    ));
                    ui.painter().line_segment(
                        [
                            egui::pos2(rect.left() - 3., rect.top() - 5.),
                            egui::pos2(rect.left() - 3., rect.bottom() + 5.),
                        ],
                        visuals.bg_stroke,
                    );
                })
                .show_ui(ui, |ui| {
                    ui.set_min_width(width.max(130.));
                    for &(v, text) in items {
                        let r = ui.selectable_value(value, v.into(), text);
                        choices.insert(v.into(), r.rect);
                    }
                })
                .response
        })
        .inner;
    record(controls, id, ui, &r, choices);
    r
}
fn labelled_row(
    ui: &mut egui::Ui,
    label: &str,
    tooltip: Option<&str>,
    content: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(152., 26.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(152.);
                ui.label(label);
                if let Some(t) = tooltip {
                    help(ui, t);
                }
            },
        );
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 26.),
            egui::Layout::left_to_right(egui::Align::Center),
            content,
        );
    });
}
fn labelled_combo(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    id: &str,
    value: &mut String,
    items: &[&str],
    width: f32,
    tooltip: Option<&str>,
) {
    labelled_row(ui, id, tooltip, |ui| {
        combo(ui, controls, id, value, items, width);
    });
}
#[allow(clippy::too_many_arguments)]
fn labelled_combo_labels(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    id: &str,
    label: &str,
    value: &mut String,
    items: &[(&str, &str)],
    width: f32,
    tooltip: Option<&str>,
) {
    labelled_row(ui, label, tooltip, |ui| {
        combo_labels(ui, controls, id, value, items, width, "");
    });
}
fn numeric(
    ui: &mut egui::Ui,
    value: &mut f64,
    min: f64,
    max: f64,
    decimals: usize,
    width: f32,
) -> Response {
    let mut response = None;
    ui.allocate_ui_with_layout(
        egui::vec2(width, 24.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.;
            ui.spacing_mut().button_padding.y = 3.;
            let step: f64 = if decimals == 0 { 1. } else { 0.05 };
            let r = ui.add_sized(
                [width - 16., 24.],
                egui::DragValue::new(value)
                    .range(min..=max)
                    .speed(step)
                    .fixed_decimals(decimals)
                    .custom_formatter(move |n, _| {
                        if decimals == 0 {
                            commas(n as i64)
                        } else {
                            format!("{n:.decimals$}")
                        }
                    })
                    .custom_parser(|s| s.replace(',', "").parse().ok()),
            );
            let spinner = ui
                .vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    ui.spacing_mut().interact_size = egui::vec2(16., 12.);
                    ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                    let mut responses = Vec::new();
                    for sign in [1., -1.] {
                        let (rect, r) =
                            ui.allocate_exact_size(egui::vec2(16., 12.), egui::Sense::click());
                        let c = rect.center();
                        let visuals = ui.style().interact(&r);
                        ui.painter().rect(
                            rect,
                            0.,
                            visuals.bg_fill,
                            visuals.bg_stroke,
                            egui::StrokeKind::Inside,
                        );
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![
                                c + egui::vec2(-3., 2. * sign),
                                c + egui::vec2(3., 2. * sign),
                                c + egui::vec2(0., -2. * sign),
                            ],
                            ui.visuals().text_color(),
                            egui::Stroke::NONE,
                        ));
                        if r.clicked() {
                            *value = (*value + step * sign as f64).clamp(min, max);
                        }
                        responses.push(r);
                    }
                    let mut combined = responses[0].union(responses[1].clone());
                    if combined.clicked() {
                        combined.mark_changed();
                    }
                    combined
                })
                .inner;
            response = Some(r.union(spinner));
        },
    );
    response.unwrap()
}
#[allow(clippy::too_many_arguments)]
fn numeric_row(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    p: &mut Profile,
    key: &str,
    label: &str,
    min: f64,
    max: f64,
    decimals: usize,
    width: f32,
) {
    labelled_row(ui, label, None, |ui| {
        numeric_field(ui, controls, p, key, min, max, decimals, width);
    });
}
#[allow(clippy::too_many_arguments)]
fn numeric_field(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    p: &mut Profile,
    key: &str,
    min: f64,
    max: f64,
    decimals: usize,
    width: f32,
) {
    let mut v = p.number(key);
    let r = numeric(ui, &mut v, min, max, decimals, width);
    if r.changed() {
        if decimals == 0 {
            p.set(key, v as i64);
        } else {
            p.set(key, v);
        }
    }
    record(controls, key, ui, &r, BTreeMap::new());
}
fn path_row(ui: &mut egui::Ui, label: &str, value: &mut String, tooltip: Option<&str>) {
    labelled_row(ui, label, tooltip, |ui| {
        ui.add_sized(
            [ui.available_width(), 24.],
            egui::TextEdit::singleline(value),
        );
    });
}
fn bool_field(ui: &mut egui::Ui, p: &mut Profile, key: &str, label: &str) {
    let mut v = p.boolean(key);
    if checkbox(ui, &mut v, label).changed() {
        p.set(key, v);
    }
}
fn compact_slider(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    id: &str,
    index: &mut usize,
    count: usize,
) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 26.),
        egui::Sense::click_and_drag(),
    );
    let rail = Rect::from_min_max(
        egui::pos2(rect.left() + 4., rect.top() + 11.),
        egui::pos2(rect.right() - 8., rect.top() + 13.),
    );
    if (r.clicked() || r.dragged())
        && let Some(p) = r.interact_pointer_pos()
    {
        let value = (((p.x - rail.left()) / rail.width()).clamp(0., 1.) * (count - 1) as f32)
            .round() as usize;
        if value != *index {
            *index = value;
            r.mark_changed();
        }
        r.request_focus();
    }
    if r.has_focus() {
        let delta = ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp) {
                1
            } else if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown) {
                -1
            } else {
                0
            }
        });
        if delta != 0 {
            let v = (*index as isize + delta).clamp(0, count as isize - 1) as usize;
            if v != *index {
                *index = v;
                r.mark_changed();
            }
        }
    }
    let border = ui.visuals().widgets.inactive.bg_stroke.color;
    ui.painter().rect_filled(rail, 0., border);
    for n in 0..count {
        let x = rail.left() + n as f32 / (count - 1).max(1) as f32 * rail.width();
        ui.painter().line_segment(
            [
                egui::pos2(x, rail.bottom() + 3.),
                egui::pos2(x, rail.bottom() + 6.),
            ],
            egui::Stroke::new(1., border),
        );
    }
    let x = rail.left() + *index as f32 / (count - 1).max(1) as f32 * rail.width();
    ui.painter()
        .circle_filled(egui::pos2(x, rail.center().y), 5.5, ACCENT);
    record(controls, id, ui, &r, BTreeMap::new());
    r
}
fn context_controls(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    p: &mut Profile,
    max: i64,
    show_turbo: bool,
) {
    section(ui, "Context & memory");
    let width = ui.available_width();
    ui.horizontal(|ui|{ui.label("Context");help(ui,"Exact imported values are preserved. The slider uses context landmarks; model limits and memory recommendations are shown separately.");ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{let mut value=p.int("ContextSize") as f64;let r=numeric(ui,&mut value,256.,max as f64,0,118.);if r.changed(){p.set("ContextSize",value as i64);}record(controls,"ContextExact",ui,&r,BTreeMap::new());});});
    let mut stops = vec![
        256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536, 98304, 131072, 196608, 262144,
        524288, 1048576,
    ];
    stops.retain(|v| *v <= max);
    if stops.last() != Some(&max) {
        stops.push(max);
    }
    // Match the C# landmarks, including the exact current imported value.
    stops.push(p.int("ContextSize"));
    stops.sort_unstable();
    stops.dedup();
    let mut index = stops
        .iter()
        .enumerate()
        .min_by_key(|(_, v)| (**v - p.int("ContextSize")).unsigned_abs())
        .map(|(i, _)| i)
        .unwrap_or(0);
    if compact_slider(ui, controls, "ContextSize", &mut index, stops.len()).changed() {
        p.set("ContextSize", stops[index]);
    }
    ui.add_space(16.);
    for (key, label) in [("CacheK", "K cache"), ("CacheV", "V cache")] {
        ui.horizontal(|ui|{ui.label(label);help(ui,"The slider and dropdown edit the same cache setting. Choosing an ordinary cache type turns TurboQuant off. Restart to apply changes.");ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{let mut value=p.text(key);let old=value.clone();combo(ui,controls,key,&mut value,CACHE_TYPES,118.);if value!=old{p.set_cache(key,&value);}});});
        let mut index = CACHE_TYPES
            .iter()
            .position(|c| *c == p.text(key))
            .unwrap_or(1);
        if compact_slider(
            ui,
            controls,
            &format!("{key}Slider"),
            &mut index,
            CACHE_TYPES.len(),
        )
        .changed()
        {
            p.set_cache(key, CACHE_TYPES[index]);
        }
        ui.add_space(16.);
    }
    if show_turbo {
        section(ui, "TurboQuant KV cache (Experimental)");
        ui.horizontal(|ui|{checkbox(ui,&mut p.turbo_quant_enabled,"Use TurboQuant for this model");help(ui,"Compresses the attention cache after writing it; model weights are preserved. Requires the experimental CUDA runtime and Flash Attention.");});
        labelled_combo_labels(
            ui,
            controls,
            "TurboQuant preset",
            "Preset",
            &mut p.turbo_quant_preset,
            &[
                ("Quality-first", "Quality-first"),
                ("Balanced", "Balanced"),
                ("Memory saver", "Memory saver"),
                ("Custom", "Custom"),
            ],
            150.,
            Some(
                "Quality-first uses Q8 K and Turbo4 V. More aggressive presets need validation on your model.",
            ),
        );
        if p.turbo_quant_preset == "Custom" {
            for (key, label, value) in [
                ("TurboQuant K", "K cache", &mut p.turbo_quant_k),
                ("TurboQuant V", "V cache", &mut p.turbo_quant_v),
            ] {
                labelled_combo_labels(
                    ui,
                    controls,
                    key,
                    label,
                    value,
                    &[("Q8_0", "Q8_0"), ("Turbo4", "Turbo4"), ("Turbo3", "Turbo3")],
                    110.,
                    None,
                );
            }
        }
    }
    ui.set_min_width(width);
}
fn performance_controls(
    ui: &mut egui::Ui,
    controls: &mut BTreeMap<String, Control>,
    p: &mut Profile,
) {
    section(ui, "Everyday performance");
    let width = ui.available_width();
    let half = (width - 8.) * 0.5;
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(half, 26.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(half);
                let mut thinking = p.boolean("Thinking");
                if checkbox(ui, &mut thinking, "Thinking enabled").changed() {
                    p.set_thinking(thinking);
                }
            },
        );
        ui.label("Effort");
        let mut value = p.text("ReasoningEffort");
        combo(
            ui,
            controls,
            "Reasoning effort",
            &mut value,
            &["low", "medium", "high", "xhigh", "max"],
            106.,
        );
        p.set("ReasoningEffort", value);
    });
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(half, 26.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(half);
                ui.add_sized([52., 24.], egui::Label::new("CPU"));
                numeric_field(ui, controls, p, "Threads", 1., 256., 0, 82.);
            },
        );
        ui.add_sized([50., 24.], egui::Label::new("GPU"));
        let mut layers = p.text("GpuLayers");
        combo(
            ui,
            controls,
            "GpuLayers",
            &mut layers,
            &["ALL", "64", "48", "32", "16", "0"],
            82.,
        );
        p.set("GpuLayers", layers);
    });
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(half, 26.),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(half);
                ui.add_sized([52., 24.], egui::Label::new("Batch"));
                numeric_field(ui, controls, p, "BatchSize", 1., 65536., 0, 82.);
            },
        );
        ui.add_sized([58., 24.], egui::Label::new("UBatch"));
        numeric_field(ui, controls, p, "UBatchSize", 1., 65536., 0, 82.);
    });
    bool_field(ui, p, "FlashAttention", "Flash Attention");
    ui.horizontal_wrapped(|ui|{secondary(ui,if p.boolean("CpuMoe"){format!("CPU placement: {} expert layers",p.int("CpuMoeLayers"))}else if p.text("GpuLayers")=="ALL"{"CPU placement: none requested; all layers on GPU".into()}else{format!("CPU placement: GPU layer limit {}",p.text("GpuLayers"))});help(ui,"Placement is estimated from the model layout. Hybrid or incomplete metadata remains approximate.");});
    labelled_combo(
        ui,
        controls,
        "Memory safety",
        &mut p.memory_safety,
        POLICIES,
        116.,
        Some(
            "Reserves RAM and VRAM headroom. Relaxed warns or confirms; Strict can block an unsafe estimate.",
        ),
    );
    if p.memory_safety == "Custom" {
        labelled_row(ui, "VRAM reserve GB", None, |ui| {
            numeric(ui, &mut p.custom_vram_reserve_gi_b, 0., 128., 1, 100.);
        });
        labelled_row(ui, "RAM reserve GB", None, |ui| {
            numeric(ui, &mut p.custom_ram_reserve_gi_b, 0., 1024., 1, 100.);
        });
        labelled_combo(
            ui,
            controls,
            "Over budget action",
            &mut p.custom_over_budget_action,
            &["Warn", "Confirm", "Block"],
            120.,
            None,
        );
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
            dropdown: [
                "Theme",
                "profile",
                "CacheK",
                "CacheV",
                "GpuLayers",
                "Memory safety",
                "Over budget action",
                "Reasoning effort",
                "TurboQuant preset",
                "TurboQuant K",
                "TurboQuant V",
                "MTP",
                "N-gram",
                "Runtime",
                "Backend",
                "Default memory safety",
            ]
            .contains(&id),
        },
    );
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
fn diagnostic_report(settings: &Settings, snapshot: &Snapshot) -> String {
    let text = format!(
        "llama.cpp Launcher\nApplication {}\nBackend: {}\nEngine: {}\nServer: {}\n\n{}\n",
        crate::VERSION,
        snapshot.backend,
        snapshot.engine_version,
        snapshot.runtime.state,
        snapshot.runtime.logs
    );
    let mut secrets = vec![
        settings.api_key.clone(),
        settings.legacy_common.clone(),
        settings.legacy_settings.clone(),
        settings.legacy_desktop.clone(),
        settings.models_directory.clone(),
        snapshot.lan_address.clone(),
    ];
    for p in &settings.models {
        secrets.extend([
            p.path.clone(),
            p.draft_model.clone(),
            p.text("Mmproj"),
            p.text("ChatTemplate"),
        ]);
    }
    crate::runtime::redact(&text, &secrets)
}
fn analyze(store: &ConfigStore, engines: &Engines, snap: &mut Snapshot) -> anyhow::Result<()> {
    snap.hardware = hardware::detect();
    snap.lan_address = if store.value.lan {
        crate::integration::lan_address()
    } else {
        String::new()
    };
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
            Action::OpenQwen => {
                crate::integration::open_path(Path::new(&self.store.value.legacy_desktop))?
            }
            Action::OpenSettings => crate::integration::open_path(&self.store.root)?,
            Action::Licenses => crate::integration::open_path(
                &self.engines.app.join("licenses/Rust-THIRD-PARTY.md"),
            )?,
            Action::SaveReport => {
                self.snapshot.runtime = self.runtime.status.clone();
                std::fs::write(
                    path.as_ref()
                        .ok_or_else(|| anyhow::anyhow!("No report destination selected"))?,
                    diagnostic_report(&self.store.value, &self.snapshot),
                )?;
                self.snapshot.message =
                    "Diagnostic report saved with configured secrets and paths redacted".into();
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
            Action::SaveReport => {
                path = rfd::FileDialog::new()
                    .set_file_name("llama-launcher-report.txt")
                    .save_file()
            }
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
                let selected = if *key == "models" {
                    rfd::FileDialog::new().pick_folder()
                } else {
                    rfd::FileDialog::new().pick_file()
                };
                if let Some(path) = selected {
                    let value = path.to_string_lossy().into_owned();
                    match *key {
                        "common" => self.view.settings.legacy_common = value,
                        "qwen" => self.view.settings.legacy_settings = value,
                        "desktop" => self.view.settings.legacy_desktop = value,
                        "models" => self.view.settings.models_directory = value,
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
                    self.view.dirty = true;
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
        if matches!(action, Action::Add | Action::Stage | Action::SaveReport) && path.is_none() {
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
                Event::Settings(s) => {
                    self.view.settings = *s;
                    self.view.dirty = false;
                }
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
