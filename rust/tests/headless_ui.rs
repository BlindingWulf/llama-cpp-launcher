// Mutate explicit fixture defaults to make each tested difference visible.
#![allow(clippy::field_reassign_with_default)]
//! These events belong to an in-memory egui Context. No native window is created.
use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use launcher::{
    config::{CACHE_TYPES, Profile, Settings},
    ui::View,
};
fn view() -> View {
    let mut s = Settings::default();
    let mut p = Profile::default();
    p.memory_safety = "Custom".into();
    p.turbo_quant_preset = "Custom".into();
    p.name = "Fixture model".into();
    s.active_id = p.id.clone();
    s.models.push(p);
    s.models.push(Profile {
        name: "Second fixture".into(),
        ..Default::default()
    });
    s.show_turbo_quant_controls = true;
    View::new(s)
}
fn frame(ctx: &egui::Context, v: &mut View, time: f64, events: Vec<Event>) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 4200.))),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ui| {
            v.render(ui);
        },
    );
    output.textures_delta.clear();
    output
}
fn move_to(p: Pos2) -> Vec<Event> {
    vec![Event::PointerMoved(p)]
}
fn click(p: Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(p),
        Event::PointerButton {
            pos: p,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    ]
}
fn painted(shape: &egui::epaint::Shape, rect: Rect, color: egui::Color32) -> bool {
    match shape {
        egui::epaint::Shape::Rect(r) => r.rect.intersects(rect) && r.fill == color,
        egui::epaint::Shape::Vec(items) => items.iter().any(|s| painted(s, rect, color)),
        _ => false,
    }
}
#[test]
fn all_dropdowns_keep_painted_hover_then_clear() {
    let mut cases = 0;
    for theme in ["Dark", "Light", "System", "Midnight"] {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            for page in 0..5 {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(scale);
                let mut v = view();
                v.settings.theme = theme.into();
                v.page = page;
                frame(&ctx, &mut v, 0., vec![]);
                frame(&ctx, &mut v, 0.1, vec![]);
                frame(&ctx, &mut v, 0.2, vec![]);
                frame(&ctx, &mut v, 0.3, vec![]);
                let names = v
                    .controls
                    .iter()
                    .filter(|(_, c)| c.dropdown)
                    .map(|(name, _)| name.clone())
                    .collect::<Vec<_>>();
                let mut time = 1.;
                for name in names {
                    let rect = v.controls[&name].rect;
                    let inactive = v.controls[&name].fill;
                    frame(&ctx, &mut v, time, move_to(rect.center()));
                    time += 0.1;
                    let hovered = v.controls[&name].fill;
                    assert!(v.controls[&name].hovered, "{theme} {scale} {name}");
                    assert_ne!(inactive, hovered, "hover must change color: {name}");
                    for _ in 0..8 {
                        let output = frame(&ctx, &mut v, time, move_to(rect.center()));
                        time += 0.1;
                        assert!(
                            v.controls[&name].hovered,
                            "hover lost: {theme} {scale} {page} {name} original={rect:?} current={:?}",
                            v.controls[&name].rect
                        );
                        assert_eq!(v.controls[&name].fill, hovered, "hover flashed: {name}");
                        assert!(
                            output
                                .shapes
                                .iter()
                                .any(|s| painted(&s.shape, rect, hovered)),
                            "hover fill must actually be painted: {name}"
                        );
                    }
                    frame(&ctx, &mut v, time, move_to(Pos2::new(1190., 4190.)));
                    time += 0.1;
                    assert!(!v.controls[&name].hovered);
                    assert_eq!(v.controls[&name].fill, inactive);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 400);
}
#[test]
fn every_dropdown_opens_and_selects_with_virtual_pointer() {
    for page in [0, 1] {
        let names = if page == 0 {
            vec![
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
            ]
        } else {
            vec![
                "MTP",
                "N-gram",
                "Runtime",
                "Backend",
                "Default memory safety",
            ]
        };
        for name in names {
            let mut v = view();
            v.page = page;
            let ctx = egui::Context::default();
            frame(&ctx, &mut v, 0., vec![]);
            frame(&ctx, &mut v, 0.1, vec![]);
            frame(&ctx, &mut v, 0.2, vec![]);
            frame(&ctx, &mut v, 0.3, vec![]);
            let center = v.controls[name].rect.center();
            frame(&ctx, &mut v, 1., click(center, true));
            frame(&ctx, &mut v, 1.1, click(center, false));
            frame(&ctx, &mut v, 1.2, vec![]);
            frame(&ctx, &mut v, 1.25, vec![]);
            let choices = v.controls[name].choices.clone();
            assert!(!choices.is_empty(), "{name} did not open");
            let (value, rect) = choices.iter().nth(1).unwrap();
            let target = rect.center();
            frame(&ctx, &mut v, 1.3, click(target, true));
            frame(&ctx, &mut v, 1.4, click(target, false));
            let p = &v.settings.models[0];
            let actual = match name {
                "profile" => v.settings.active_id.clone(),
                "Runtime" => p.runtime_id.clone(),
                "Backend" => v.settings.backend.clone(),
                "Memory safety" => p.memory_safety.clone(),
                "Over budget action" => p.custom_over_budget_action.clone(),
                "MTP" => p.acceleration.clone(),
                "N-gram" => p.ngram.clone(),
                "TurboQuant preset" => p.turbo_quant_preset.clone(),
                "TurboQuant K" => p.turbo_quant_k.clone(),
                "TurboQuant V" => p.turbo_quant_v.clone(),
                "Theme" => v.settings.theme.clone(),
                "Default memory safety" => v.settings.default_memory_safety.clone(),
                "Reasoning effort" => p.text("ReasoningEffort"),
                key => p.text(key),
            };
            assert_eq!(&actual, value, "{name} did not apply the chosen value");
        }
    }
}
#[test]
fn every_cache_selection_clears_turbo_override() {
    for key in ["CacheK", "CacheV"] {
        for label in CACHE_TYPES {
            let mut v = view();
            v.page = 0;
            v.settings.models[0].turbo_quant_enabled = true;
            if *label == "F16" {
                v.settings.models[0].set(key, "F32");
            }
            let ctx = egui::Context::default();
            frame(&ctx, &mut v, 0., vec![]);
            frame(&ctx, &mut v, 0.1, vec![]);
            frame(&ctx, &mut v, 0.2, vec![]);
            frame(&ctx, &mut v, 0.3, vec![]);
            let c = v.controls[key].rect.center();
            frame(&ctx, &mut v, 1., click(c, true));
            frame(&ctx, &mut v, 1.1, click(c, false));
            frame(&ctx, &mut v, 1.2, vec![]);
            frame(&ctx, &mut v, 1.25, vec![]);
            let option = v.controls[key].choices[*label].center();
            frame(&ctx, &mut v, 1.27, move_to(option));
            let option = v.controls[key].choices[*label].center();
            frame(&ctx, &mut v, 1.3, click(option, true));
            frame(&ctx, &mut v, 1.4, click(option, false));
            assert_eq!(
                v.settings.models[0].text(key),
                *label,
                "{key} option {label} at {option:?} choices {:?}",
                v.controls[key].choices
            );
            assert!(!v.settings.models[0].turbo_quant_enabled);
        }
    }
}
#[test]
fn context_slider_changes_with_virtual_events() {
    let mut v = view();
    v.page = 0;
    let ctx = egui::Context::default();
    frame(&ctx, &mut v, 0., vec![]);
    frame(&ctx, &mut v, 0.1, vec![]);
    frame(&ctx, &mut v, 0.2, vec![]);
    frame(&ctx, &mut v, 0.3, vec![]);
    let before = v.settings.models[0].int("ContextSize");
    let r = v.controls["ContextSize"].rect;
    let point = Pos2::new(r.left() + r.width() * 0.7, r.center().y);
    frame(&ctx, &mut v, 1., click(point, true));
    frame(&ctx, &mut v, 1.1, click(point, false));
    assert_ne!(v.settings.models[0].int("ContextSize"), before);
    assert!(v.settings.models[0].int("ContextSize") >= 256);
}
#[test]
fn renderer_never_generates_effects_without_input() {
    let mut v = view();
    let ctx = egui::Context::default();
    let mut actions = vec![];
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        actions = v.render(ui);
    });
    output.textures_delta.clear();
    assert!(actions.is_empty());
}

#[test]
fn cache_sliders_and_dropdowns_share_the_same_value() {
    for key in ["CacheK", "CacheV"] {
        let mut v = view();
        v.page = 0;
        v.settings.models[0].turbo_quant_enabled = true;
        let ctx = egui::Context::default();
        frame(&ctx, &mut v, 0., vec![]);
        frame(&ctx, &mut v, 0.1, vec![]);
        frame(&ctx, &mut v, 0.2, vec![]);
        frame(&ctx, &mut v, 0.3, vec![]);
        let id = v.controls[&format!("{key}Slider")].id;
        ctx.memory_mut(|m| m.request_focus(id));
        frame(
            &ctx,
            &mut v,
            1.,
            vec![Event::Key {
                key: egui::Key::ArrowRight,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(v.settings.models[0].text(key), "BF16");
        assert!(!v.settings.models[0].turbo_quant_enabled);
    }
}

fn sized_frame(
    ctx: &egui::Context,
    v: &mut View,
    size: Vec2,
    time: f64,
    events: Vec<Event>,
) -> Vec<launcher::ui::Action> {
    let mut actions = Vec::new();
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ui| {
            actions = v.render(ui);
        },
    );
    output.textures_delta.clear();
    actions
}

#[test]
fn five_pages_keep_original_structure_and_footer_at_supported_sizes() {
    for size in [Vec2::new(960., 795.), Vec2::new(684., 561.)] {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(scale);
            let mut v = view();
            for page in 0..5 {
                v.page = page;
                for n in 0..5 {
                    sized_frame(&ctx, &mut v, size, page as f64 + n as f64 * 0.1, vec![]);
                }
                let screen = Rect::from_min_size(Pos2::ZERO, size);
                for name in [
                    "header",
                    "tabs",
                    "content",
                    "footer",
                    "footer-Start",
                    "footer-Restart",
                    "footer-Stop / Unload",
                    "footer-Save",
                ] {
                    assert!(
                        screen.contains_rect(v.layout[name]),
                        "{page} {size:?} {scale} {name} clipped: {:?}",
                        v.layout[name]
                    );
                }
                assert!(v.layout["content"].bottom() < v.layout["footer"].top());
                for name in ["CacheK", "CacheV", "MTP", "Backend"] {
                    if let Some(c) = v.controls.get(name) {
                        assert!(!c.rect.intersects(v.layout["footer"]));
                    }
                }
                if page == 0 && size.x > 700. {
                    assert!(
                        v.layout["context-column"].right() < v.layout["performance-column"].left()
                    );
                    assert_eq!(
                        v.layout["context-column"].top(),
                        v.layout["performance-column"].top()
                    );
                    assert!(
                        v.controls["CacheK"].rect.left() < v.controls["Memory safety"].rect.left()
                    );
                }
            }
        }
    }
}

#[test]
fn tabs_and_footer_use_virtual_input_on_every_page() {
    use launcher::ui::Action;
    let ctx = egui::Context::default();
    let mut v = view();
    let size = Vec2::new(960., 795.);
    let mut time = 0.;
    for _ in 0..5 {
        sized_frame(&ctx, &mut v, size, time, vec![]);
        time += 0.1;
    }
    for page in 0..5 {
        let target = v.layout[&format!("tab-{page}")].center();
        sized_frame(&ctx, &mut v, size, time, click(target, true));
        time += 0.1;
        sized_frame(&ctx, &mut v, size, time, click(target, false));
        time += 0.1;
        assert_eq!(v.page, page);
        for (label, active) in [
            ("Start", false),
            ("Restart", true),
            ("Stop / Unload", true),
            ("Save", false),
        ] {
            v.snapshot.runtime.state = if active { "Running" } else { "Stopped" }.into();
            v.snapshot.runtime.pid = if active { Some(123) } else { None };
            v.dirty = true;
            sized_frame(&ctx, &mut v, size, time, vec![]);
            time += 0.1;
            let target = v.layout[&format!("footer-{label}")].center();
            sized_frame(&ctx, &mut v, size, time, click(target, true));
            time += 0.1;
            let actions = sized_frame(&ctx, &mut v, size, time, click(target, false));
            time += 0.1;
            assert!(
                actions.iter().any(|a| matches!(
                    (label, a),
                    ("Start", Action::Start(false, false))
                        | ("Restart", Action::Start(false, true))
                        | ("Stop / Unload", Action::Stop)
                        | ("Save", Action::Save)
                )),
                "{page} {label}"
            );
        }
    }
}

#[test]
fn exact_numeric_spinner_edits_without_changing_imported_values_on_render() {
    let mut v = view();
    v.settings.models[0].set("ContextSize", 54321);
    let ctx = egui::Context::default();
    for n in 0..5 {
        frame(&ctx, &mut v, n as f64 * 0.1, vec![]);
    }
    assert_eq!(v.settings.models[0].int("ContextSize"), 54321);
    let r = v.controls["ContextExact"].rect;
    assert!(r.height() <= 26., "Spinner must stay compact: {r:?}");
    let p = Pos2::new(r.right() - 8., r.top() + 6.);
    frame(&ctx, &mut v, 1., click(p, true));
    frame(&ctx, &mut v, 1.1, click(p, false));
    assert_eq!(v.settings.models[0].int("ContextSize"), 54322);
    assert!(v.dirty);
}

#[test]
fn report_redacts_configured_secrets_paths_and_lan_address() {
    let mut v = view();
    v.settings.api_key = "synthetic-private-key".into();
    v.settings.legacy_desktop = "C:/private-fixture/qwen.exe".into();
    v.settings.models[0].path = "C:/private-fixture/model.gguf".into();
    v.snapshot.lan_address = "192.0.2.42".into();
    v.snapshot.runtime.logs = format!(
        "{} {} {} {}",
        v.settings.api_key,
        v.settings.legacy_desktop,
        v.settings.models[0].path,
        v.snapshot.lan_address
    );
    let report = v.report();
    for secret in [
        &v.settings.api_key,
        &v.settings.legacy_desktop,
        &v.settings.models[0].path,
        &v.snapshot.lan_address,
    ] {
        assert!(!report.contains(secret));
    }
    assert!(report.contains("Application"));
}
