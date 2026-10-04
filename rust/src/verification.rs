//! Headless verification entry points. They do not initialize a native window.
use anyhow::{Result, ensure};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
pub fn inference(app: &Path, model: &Path, data: PathBuf) -> Result<serde_json::Value> {
    inference_mode(app, model, data, "Off")
}
pub fn inference_mode(
    app: &Path,
    model: &Path,
    data: PathBuf,
    ngram: &str,
) -> Result<serde_json::Value> {
    let mut store = crate::config::ConfigStore::open(data)?;
    store.value.backend = "CPU".into();
    store.value.port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let p = crate::config::Profile {
        path: model.to_string_lossy().into(),
        alias: "rust-inference-test".into(),
        acceleration: "Off".into(),
        memory_safety: "Off".into(),
        ngram: ngram.into(),
        ..Default::default()
    };
    let m = crate::gguf::inspect(model)?;
    let engines = crate::engine::Engines::new(app.to_path_buf(), store.root.clone());
    let probe = engines.probe("CPU", Some(&p))?;
    let mut runtime = crate::runtime::Runtime::default();
    runtime.start(&mut store, &p, &m, "CPU", &engines, &probe)?;
    let result = (|| -> Result<serde_json::Value> {
        let start = Instant::now();
        while runtime.status.state == "Loading" {
            runtime.poll(&mut store)?;
            ensure!(
                start.elapsed() < Duration::from_secs(90),
                "Inference test startup timed out"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        ensure!(
            runtime.status.state == "Running",
            "Test engine did not become ready: {}",
            runtime.status.logs
        );
        let id = runtime.status.pid.unwrap();
        let client = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(30))
            .build()?;
        let url = format!("http://127.0.0.1:{}/v1/chat/completions", store.value.port);
        let response:serde_json::Value=client.post(url).bearer_auth(&store.value.api_key).json(&serde_json::json!({"model":p.alias,"messages":[{"role":"user","content":"Say hello in one short sentence."}],"max_tokens":16,"temperature":0})).send()?.error_for_status()?.json()?;
        ensure!(
            response["choices"][0]["message"]["content"]
                .as_str()
                .is_some_and(|s| !s.is_empty()),
            "No inference output"
        );
        Ok(
            serde_json::json!({"passed":true,"pid":id,"model_id":runtime.status.live.model_id,"effective_context":runtime.status.live.context,"completion_tokens":response["usage"]["completion_tokens"]}),
        )
    })();
    runtime.stop(&mut store)?;
    ensure!(
        crate::platform::port_owners(store.value.port)?.is_empty(),
        "Test server leaked its port"
    );
    result
}
pub fn host(app: &Path, model: &Path, data: PathBuf, report: &Path, mode: &str) -> Result<()> {
    ensure!(
        ["detach", "hold", "drop-job"].contains(&mode),
        "Invalid verification host mode"
    );
    let mut store = crate::config::ConfigStore::open(data)?;
    store.value.backend = "CPU".into();
    store.value.port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let p = crate::config::Profile {
        path: model.to_string_lossy().into(),
        alias: "rust-lifecycle-test".into(),
        acceleration: "Off".into(),
        memory_safety: "Off".into(),
        ..Default::default()
    };
    store.value.active_id = p.id.clone();
    store.value.models = vec![p.clone()];
    store.save()?;
    let m = crate::gguf::inspect(model)?;
    let engines = crate::engine::Engines::new(app.to_path_buf(), store.root.clone());
    let probe = engines.probe("CPU", Some(&p))?;
    let mut runtime = crate::runtime::Runtime::default();
    runtime.start(&mut store, &p, &m, "CPU", &engines, &probe)?;
    let deadline = Instant::now();
    while runtime.status.state == "Loading" {
        runtime.poll(&mut store)?;
        ensure!(
            deadline.elapsed() < Duration::from_secs(90),
            "Lifecycle startup timed out"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    ensure!(
        runtime.status.state == "Running",
        "Lifecycle server failed: {}",
        runtime.status.logs
    );
    if mode == "detach" {
        runtime.detach(&mut store)?;
    }
    crate::config::atomic_json(
        report,
        &serde_json::json!({"passed":true,"pid":runtime.status.pid,"port":store.value.port,"mode":mode}),
        false,
    )?;
    if mode == "hold" {
        loop {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    Ok(())
}
pub fn reconnect_stop(data: PathBuf) -> Result<serde_json::Value> {
    let mut store = crate::config::ConfigStore::open(data)?;
    let mut runtime = crate::runtime::Runtime::default();
    ensure!(runtime.reconnect(&mut store)?, "No detached server");
    let pid = runtime.status.pid;
    runtime.stop(&mut store)?;
    ensure!(
        crate::platform::port_owners(store.value.port)?.is_empty(),
        "Detached server leaked its port"
    );
    Ok(serde_json::json!({"passed":true,"reconnected_pid":pid,"stopped":true}))
}
