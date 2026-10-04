#![cfg_attr(windows, windows_subsystem = "windows")]
use anyhow::{Context, Result};
use std::path::PathBuf;
fn main() {
    if let Err(error) = run() {
        let args: Vec<String> = std::env::args().collect();
        let report = args
            .windows(2)
            .find(|a| a[0] == "--report")
            .map(|a| PathBuf::from(&a[1]));
        if let Some(path) = report {
            let _ = launcher::config::atomic_json(
                &path,
                &serde_json::json!({"passed":false,"error":error.to_string()}),
                false,
            );
        } else {
            eprintln!("{error:#}");
        }
        std::process::exit(1);
    }
}
fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| args.windows(2).find(|a| a[0] == flag).map(|a| a[1].clone());
    let root = value("--data-dir")
        .map(PathBuf::from)
        .unwrap_or_else(launcher::config::ConfigStore::default_root);
    let app = value("--app-root").map(PathBuf::from).unwrap_or(
        std::env::current_exe()?
            .parent()
            .context("No application folder")?
            .to_path_buf(),
    );
    if args.first().is_some_and(|a| a == "--firewall") {
        launcher::integration::configure_firewall(
            &PathBuf::from(args.get(1).context("Missing engine")?),
            args.get(2).context("Missing port")?.parse()?,
        )?;
        return Ok(());
    }
    let mut store = launcher::config::ConfigStore::open(root)?;
    if args.iter().any(|a| a == "--initialize-only") {
        store.save()?;
        return Ok(());
    }
    if let Some(model) = value("--inspect") {
        let info = launcher::gguf::inspect(&PathBuf::from(model))?;
        launcher::config::atomic_json(
            &PathBuf::from(value("--report").context("--inspect needs --report")?),
            &info,
            false,
        )?;
        return Ok(());
    }
    if let Some(model) = value("--verify-inference") {
        anyhow::ensure!(
            value("--data-dir").is_some(),
            "Verification requires an isolated --data-dir"
        );
        let report = launcher::verification::inference_mode(
            &app,
            &PathBuf::from(model),
            store.root,
            &value("--ngram").unwrap_or_else(|| "Off".into()),
        )?;
        launcher::config::atomic_json(
            &PathBuf::from(value("--report").context("Inference check needs --report")?),
            &report,
            false,
        )?;
        return Ok(());
    }
    if let Some(model) = value("--verification-host") {
        anyhow::ensure!(
            value("--data-dir").is_some(),
            "Verification requires an isolated --data-dir"
        );
        launcher::verification::host(
            &app,
            &PathBuf::from(model),
            store.root,
            &PathBuf::from(value("--report").context("Missing host report")?),
            &value("--mode").unwrap_or_else(|| "detach".into()),
        )?;
        return Ok(());
    }
    if args.iter().any(|a| a == "--reconnect-stop") {
        anyhow::ensure!(
            value("--data-dir").is_some(),
            "Verification requires an isolated --data-dir"
        );
        let report = launcher::verification::reconnect_stop(store.root)?;
        launcher::config::atomic_json(
            &PathBuf::from(value("--report").context("Missing reconnect report")?),
            &report,
            false,
        )?;
        return Ok(());
    }
    if let Some(path) = value("--import-only") {
        store.import(&PathBuf::from(path))?;
        return Ok(());
    }
    anyhow::ensure!(
        args.is_empty()
            || args
                .chunks(2)
                .all(|a| a.len() == 2 && ["--app-root", "--data-dir"].contains(&a[0].as_str())),
        "Unknown command-line option"
    );
    let instance = launcher::platform::Instance::acquire(&store.root)?;
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([
                store.value.window_width.max(840) as f32,
                store.value.window_height.max(650) as f32,
            ])
            .with_min_inner_size([780., 600.]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let app = launcher::ui::NativeApp::new(store, app, instance);
    eframe::run_native(
        "llama.cpp Launcher Rust",
        options,
        Box::new(move |_| Ok(Box::new(app))),
    )
    .map_err(|e| anyhow::anyhow!("Unable to open the launcher: {e}"))?;
    Ok(())
}
