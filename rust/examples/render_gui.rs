//! Render the real launcher view in memory, without a window or desktop input.
//! Fixtures are synthetic; no installed settings, hardware detection or LAN discovery.
#![allow(clippy::field_reassign_with_default)]
use eframe::egui::{self, Color32, Pos2, Rect, TextureId, Vec2};
use launcher::{
    config::{EXPERIMENTAL, Profile, Settings},
    gguf::ModelInfo,
    hardware::{Gpu, Hardware},
    ui::View,
};
use std::{collections::HashMap, path::Path};

fn fixture() -> View {
    let mut s = Settings::default();
    s.api_key = "synthetic-example-key".repeat(3);
    s.backend = "CUDA".into();
    s.lan = true;
    s.show_turbo_quant_controls = true;
    let mut p = Profile::default();
    p.name = "Q5 K XL - Dynamic V3.0 (best quality)".into();
    p.alias = "example-qwen".into();
    p.memory_safety = "Relaxed".into();
    p.acceleration = "Force MTP (Experimental)".into();
    p.runtime_id = EXPERIMENTAL.into();
    for (k, v) in [
        ("ContextSize", 65536),
        ("Threads", 6),
        ("BatchSize", 4096),
        ("UBatchSize", 4096),
        ("MtpDraftMax", 2),
    ] {
        p.set(k, v);
    }
    p.set("CacheK", "Q8_0");
    p.set("CacheV", "Q8_0");
    p.set("ReasoningEffort", "xhigh");
    s.active_id = p.id.clone();
    s.models.push(p);
    let mut v = View::new(s);
    v.snapshot.backend = "CUDA".into();
    v.snapshot.engine_version = "10726 (example build)".into();
    v.snapshot.lan_address = "192.0.2.10".into();
    v.snapshot.hardware = Hardware {
        cores: 8,
        threads: 16,
        ram_gib: 64.,
        available_ram_gib: 52.,
        gpus: vec![Gpu {
            name: "Example GPU".into(),
            vendor: "NVIDIA".into(),
            total_gib: 32.,
            available_gib: 30.,
            estimated: true,
        }],
        ..Default::default()
    };
    v.snapshot.model = Some(ModelInfo {
        architecture: "qwen35".into(),
        parameters: 27_320_000_000,
        bytes: 20_830_000_000,
        quantization: "Q5_K_M".into(),
        native_context: 262144,
        layers: 64,
        kv_heads: 8,
        key_length: 128,
        value_length: 128,
        shards: 1,
        ..Default::default()
    });
    v
}
fn channel(c: Color32) -> [f32; 4] {
    let a = c.to_array();
    a.map(|v| v as f32 / 255.)
}
fn sample(t: &egui::ColorImage, u: f32, v: f32) -> [f32; 4] {
    let x = u * t.size[0] as f32 - 0.5;
    let y = v * t.size[1] as f32 - 0.5;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let mut out = [0.; 4];
    for (dx, wx) in [(0, 1. - fx), (1, fx)] {
        for (dy, wy) in [(0, 1. - fy), (1, fy)] {
            let cx = (ix + dx).clamp(0, t.size[0] as i32 - 1) as usize;
            let cy = (iy + dy).clamp(0, t.size[1] as i32 - 1) as usize;
            let c = channel(t.pixels[cy * t.size[0] + cx]);
            for k in 0..4 {
                out[k] += c[k] * wx * wy;
            }
        }
    }
    out
}
fn edge(a: Pos2, b: Pos2, p: Pos2) -> f32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}
fn render(page: usize, path: &Path, width: usize, height: usize) -> anyhow::Result<()> {
    let ctx = egui::Context::default();
    let mut view = fixture();
    view.page = page;
    let mut textures: HashMap<TextureId, egui::ColorImage> = HashMap::new();
    let mut shapes = vec![];
    for frame in 0..8 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(width as f32, height as f32),
                )),
                time: Some(frame as f64 * 0.1),
                ..Default::default()
            },
            |ui| {
                view.render(ui);
            },
        );
        for (id, deltas) in std::mem::take(&mut output.textures_delta.set) {
            for delta in deltas {
                let egui::ImageData::Color(image) = delta.image;
                if let Some([x, y]) = delta.pos {
                    let t = textures.get_mut(&id).unwrap();
                    for row in 0..image.size[1] {
                        let dst = (y + row) * t.size[0] + x;
                        let src = row * image.size[0];
                        t.pixels[dst..dst + image.size[0]]
                            .copy_from_slice(&image.pixels[src..src + image.size[0]]);
                    }
                } else {
                    textures.insert(id, (*image).clone());
                }
            }
        }
        output.textures_delta.clear();
        shapes = output.shapes;
    }
    let mut pixels = vec![[25. / 255., 25. / 255., 25. / 255., 1.]; width * height];
    for primitive in ctx.tessellate(shapes, 1.) {
        let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
            continue;
        };
        let tex = &textures[&mesh.texture_id];
        for tri in mesh.indices.as_chunks::<3>().0 {
            let a = mesh.vertices[tri[0] as usize];
            let b = mesh.vertices[tri[1] as usize];
            let c = mesh.vertices[tri[2] as usize];
            let area = edge(a.pos, b.pos, c.pos);
            if area.abs() < 0.00001 {
                continue;
            }
            let minx = a
                .pos
                .x
                .min(b.pos.x)
                .min(c.pos.x)
                .max(primitive.clip_rect.left())
                .max(0.)
                .floor() as usize;
            let miny = a
                .pos
                .y
                .min(b.pos.y)
                .min(c.pos.y)
                .max(primitive.clip_rect.top())
                .max(0.)
                .floor() as usize;
            let maxx = a
                .pos
                .x
                .max(b.pos.x)
                .max(c.pos.x)
                .min(primitive.clip_rect.right())
                .min(width as f32)
                .ceil() as usize;
            let maxy = a
                .pos
                .y
                .max(b.pos.y)
                .max(c.pos.y)
                .min(primitive.clip_rect.bottom())
                .min(height as f32)
                .ceil() as usize;
            let ca = channel(a.color);
            let cb = channel(b.color);
            let cc = channel(c.color);
            for y in miny..maxy {
                for x in minx..maxx {
                    let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                    if !primitive.clip_rect.contains(p) {
                        continue;
                    }
                    let wa = edge(b.pos, c.pos, p) / area;
                    let wb = edge(c.pos, a.pos, p) / area;
                    let wc = 1. - wa - wb;
                    if wa < 0. || wb < 0. || wc < 0. {
                        continue;
                    }
                    let t = sample(
                        tex,
                        wa * a.uv.x + wb * b.uv.x + wc * c.uv.x,
                        wa * a.uv.y + wb * b.uv.y + wc * c.uv.y,
                    );
                    let mut src = [0.; 4];
                    for k in 0..4 {
                        src[k] = t[k] * (wa * ca[k] + wb * cb[k] + wc * cc[k]);
                    }
                    let dst = &mut pixels[y * width + x];
                    for k in 0..4 {
                        dst[k] = src[k] + dst[k] * (1. - src[3]);
                    }
                }
            }
        }
    }
    let data = pixels
        .iter()
        .flat_map(|p| p.iter().map(|c| (c.clamp(0., 1.) * 255.).round() as u8))
        .collect::<Vec<_>>();
    let mut encoder = png::Encoder::new(std::fs::File::create(path)?, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&data)?;
    Ok(())
}
fn main() -> anyhow::Result<()> {
    let output = std::env::args()
        .nth(1)
        .unwrap_or_else(|| ".test-output/gui-faithful".into());
    std::fs::create_dir_all(&output)?;
    for (page, name) in ["model", "advanced", "network", "diagnostics", "about"]
        .iter()
        .enumerate()
    {
        render(
            page,
            &Path::new(&output).join(format!("{name}.png")),
            960,
            795,
        )?;
    }
    render(0, &Path::new(&output).join("model-narrow.png"), 684, 561)?;
    println!("Rendered six launcher views in memory to {output}");
    Ok(())
}
