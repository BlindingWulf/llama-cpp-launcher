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
    for theme in ["Dark", "Light", "Midnight"] {
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            for page in [1, 2] {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(scale);
                let mut v = view();
                v.settings.theme = theme.into();
                v.page = page;
                frame(&ctx, &mut v, 0., vec![]);
                frame(&ctx, &mut v, 0.1, vec![]);
                let names = v
                    .controls
                    .keys()
                    .filter(|n| {
                        ![
                            "CacheKSlider",
                            "CacheVSlider",
                            "ContextSize",
                            "Threads",
                            "ThreadsBatch",
                            "BatchSize",
                            "UBatchSize",
                            "ParallelSlots",
                            "PromptCacheMiB",
                            "WorkingSetLimitGiB",
                            "CpuMoeLayers",
                            "MtpDraftMax",
                            "MaxOutputTokens",
                        ]
                        .contains(&n.as_str())
                    })
                    .cloned()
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
                        assert!(v.controls[&name].hovered);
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
    assert_eq!(cases, 225);
}
#[test]
fn every_dropdown_opens_and_selects_with_virtual_pointer() {
    for page in [1, 2] {
        let names = if page == 1 {
            vec![
                "profile",
                "Runtime",
                "Backend",
                "CacheK",
                "CacheV",
                "Memory safety",
                "Over budget action",
                "MTP",
                "N-gram",
                "Reasoning effort",
                "TurboQuant preset",
                "TurboQuant K",
                "TurboQuant V",
            ]
        } else {
            vec!["Theme", "Default memory safety"]
        };
        for name in names {
            let mut v = view();
            v.page = page;
            let ctx = egui::Context::default();
            frame(&ctx, &mut v, 0., vec![]);
            frame(&ctx, &mut v, 0.1, vec![]);
            let center = v.controls[name].rect.center();
            frame(&ctx, &mut v, 1., click(center, true));
            frame(&ctx, &mut v, 1.1, click(center, false));
            frame(&ctx, &mut v, 1.2, vec![]);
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
            v.page = 1;
            v.settings.models[0].turbo_quant_enabled = true;
            if *label == "F16" {
                v.settings.models[0].set(key, "F32");
            }
            let ctx = egui::Context::default();
            frame(&ctx, &mut v, 0., vec![]);
            frame(&ctx, &mut v, 0.1, vec![]);
            let c = v.controls[key].rect.center();
            frame(&ctx, &mut v, 1., click(c, true));
            frame(&ctx, &mut v, 1.1, click(c, false));
            frame(&ctx, &mut v, 1.2, vec![]);
            let option = v.controls[key].choices[*label].center();
            frame(&ctx, &mut v, 1.3, click(option, true));
            frame(&ctx, &mut v, 1.4, click(option, false));
            assert_eq!(v.settings.models[0].text(key), *label);
            assert!(!v.settings.models[0].turbo_quant_enabled);
        }
    }
}
#[test]
fn context_slider_changes_with_virtual_events() {
    let mut v = view();
    v.page = 1;
    let ctx = egui::Context::default();
    frame(&ctx, &mut v, 0., vec![]);
    frame(&ctx, &mut v, 0.1, vec![]);
    let before = v.settings.models[0].int("ContextSize");
    let r = v.controls["ContextSize"].rect;
    let point = Pos2::new(r.left() + r.width() * 0.3, r.center().y);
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
        v.page = 1;
        v.settings.models[0].turbo_quant_enabled = true;
        let ctx = egui::Context::default();
        frame(&ctx, &mut v, 0., vec![]);
        frame(&ctx, &mut v, 0.1, vec![]);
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
