use crate::{
    arguments,
    config::{ConfigStore, DetachedServer, Profile, Settings, StartupRecovery},
    engine::{Engines, Probe},
    gguf::ModelInfo,
    platform::{self, Identity, Job},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
#[derive(Clone, Debug, Default)]
pub struct Live {
    pub model_id: String,
    pub model_path: String,
    pub context: i64,
}
#[derive(Clone, Debug)]
pub struct Status {
    pub state: String,
    pub message: String,
    pub live: Live,
    pub pid: Option<u32>,
    pub profile: Option<Profile>,
    pub logs: String,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            state: "Stopped".into(),
            message: String::new(),
            live: Live::default(),
            pid: None,
            profile: None,
            logs: String::new(),
        }
    }
}
pub struct Runtime {
    pub status: Status,
    child: Option<Child>,
    job: Option<Job>,
    identity: Option<Identity>,
    settings: Option<Settings>,
    log: Option<PathBuf>,
    started: Instant,
    last_check: Instant,
    working_set_gib: Option<i64>,
}
impl Default for Runtime {
    fn default() -> Self {
        Self {
            status: Status::default(),
            child: None,
            job: None,
            identity: None,
            settings: None,
            log: None,
            started: Instant::now(),
            last_check: Instant::now(),
            working_set_gib: None,
        }
    }
}
fn local_client(key: &str) -> Result<reqwest::blocking::Client> {
    let mut headers = reqwest::header::HeaderMap::new();
    if !key.is_empty() {
        headers.insert(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {key}").parse()?,
        );
    }
    Ok(reqwest::blocking::Client::builder()
        .no_proxy()
        .default_headers(headers)
        .timeout(Duration::from_secs(2))
        .build()?)
}
pub fn read_live(settings: &Settings) -> Result<Live> {
    let http = local_client(&settings.api_key)?;
    let base = format!("http://127.0.0.1:{}", settings.port);
    http.get(format!("{base}/health"))
        .send()?
        .error_for_status()?;
    let models: serde_json::Value = http
        .get(format!("{base}/v1/models"))
        .send()?
        .error_for_status()?
        .json()?;
    let model_id = models["data"][0]["id"]
        .as_str()
        .context("Server has no model ID")?
        .to_string();
    let props: serde_json::Value = http
        .get(format!("{base}/props"))
        .send()?
        .error_for_status()?
        .json()?;
    Ok(Live {
        model_id,
        model_path: props["model_path"].as_str().unwrap_or("").into(),
        context: props["default_generation_settings"]["n_ctx"]
            .as_i64()
            .unwrap_or(0),
    })
}
pub fn redact(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_string();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        out = out.replace(secret, "<redacted>");
    }
    out
}
impl Runtime {
    pub fn active(&self) -> bool {
        self.identity.is_some()
    }
    pub fn start(
        &mut self,
        store: &mut ConfigStore,
        p: &Profile,
        m: &ModelInfo,
        backend: &str,
        engines: &Engines,
        probe: &Probe,
    ) -> Result<()> {
        ensure!(
            !self.active(),
            "Stop the current server before starting another profile"
        );
        ensure!(Path::new(&p.path).is_file(), "Model file is missing");
        ensure!(!p.alias.trim().is_empty(), "Model alias must not be empty");
        ensure!(
            platform::port_owners(store.value.port)?.is_empty(),
            "Port {} is occupied; choose a different port or stop its owner explicitly",
            store.value.port
        );
        let args = arguments::build(p, &store.value, m, backend, &probe.help)?;
        let exe = fs::canonicalize(engines.executable(backend, Some(p)))?;
        let log_folder = store.root.join("logs");
        fs::create_dir_all(&log_folder)?;
        let log = log_folder.join(format!("server-{}.log", uuid::Uuid::new_v4()));
        let output = fs::File::create(&log)?;
        // Inherited file handles let a detached server continue logging after UI exit.
        let mut command = Command::new(&exe);
        command
            .args(&args)
            .current_dir(exe.parent().unwrap())
            .stdin(Stdio::null())
            .stderr(output.try_clone()?)
            .stdout(output);
        let mut child = platform::hidden(&mut command).spawn()?;
        let job = match Job::attach(&child) {
            Ok(job) => job,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error);
            }
        };
        let id = match platform::identity(child.id()) {
            Ok(id) => id,
            Err(e) => {
                let _ = child.kill();
                return Err(e);
            }
        };
        self.started = Instant::now();
        self.last_check = self.started - Duration::from_secs(3);
        self.settings = Some(store.value.clone());
        self.working_set_gib = if backend != "CPU"
            && m.validated_flash_next()
            && p.boolean("CpuMoe")
            && p.int("CpuMoeLayers") > 0
            && p.int("CpuMoeLayers") < m.layers as i64
        {
            Some(p.int("WorkingSetLimitGiB"))
        } else {
            None
        };
        if let Some(gib) = self.working_set_gib {
            platform::working_set(&id, gib)?;
        }
        self.log = Some(log.clone());
        self.status = Status {
            state: "Loading".into(),
            message: arguments::sanitized(&args),
            live: Live::default(),
            pid: Some(child.id()),
            profile: Some(p.clone()),
            logs: String::new(),
        };
        self.child = Some(child);
        self.job = Some(job);
        self.identity = Some(id);
        store.value.startup_failed = true;
        store.value.startup_recovery = Some(StartupRecovery {
            profile_id: p.id.clone(),
            runtime_id: p.runtime_id.clone(),
            backend: backend.into(),
            log_file: log.to_string_lossy().into(),
            launch_summary: arguments::sanitized(&args),
            ..Default::default()
        });
        if let Err(e) = store.save() {
            let _ = self.stop(store);
            return Err(e);
        }
        Ok(())
    }
    pub fn poll(&mut self, store: &mut ConfigStore) -> Result<()> {
        if !self.active() {
            return Ok(());
        }
        if self.last_check.elapsed() < Duration::from_millis(800) {
            return Ok(());
        }
        self.last_check = Instant::now();
        if let Some(path) = &self.log
            && let Ok(mut file) = fs::File::open(path)
        {
            use std::io::{Seek, SeekFrom};
            let len = file.metadata()?.len();
            file.seek(SeekFrom::Start(len.saturating_sub(128_000)))?;
            let mut bytes = vec![];
            file.take(128_000).read_to_end(&mut bytes)?;
            let p = self.status.profile.as_ref().unwrap();
            let s = self.settings.as_ref().unwrap();
            self.status.logs = redact(
                &String::from_utf8_lossy(&bytes),
                &[
                    s.api_key.clone(),
                    p.path.clone(),
                    p.draft_model.clone(),
                    p.text("Mmproj"),
                    p.text("ChatTemplate"),
                ],
            );
        }
        let exited = if let Some(child) = &mut self.child {
            child.try_wait()?.map(|s| s.to_string())
        } else if !platform::identity(self.identity.as_ref().unwrap().pid)
            .is_ok_and(|current| platform::same_identity(self.identity.as_ref().unwrap(), &current))
        {
            Some("server exited".into())
        } else {
            None
        };
        if let Some(exit) = exited {
            self.child = None;
            self.job = None;
            self.identity = None;
            self.status.pid = None;
            self.status.live = Live::default();
            self.status.state = "Crashed".into();
            self.status.message =
                format!("Server exited ({exit}). Read Logs, then try Safe settings.");
            store.value.detached_server = None;
            store.save()?;
            return Ok(());
        }
        if self.status.state == "Loading" {
            match read_live(self.settings.as_ref().unwrap()) {
                Ok(live) => {
                    let p = self.status.profile.as_ref().unwrap();
                    ensure!(
                        live.model_id == p.alias,
                        "Responding server has a different model ID"
                    );
                    ensure!(
                        live.model_path.is_empty() || same_path(&live.model_path, &p.path),
                        "Responding server has a different model path"
                    );
                    let id = self.identity.as_ref().unwrap();
                    ensure!(
                        platform::port_owners(self.settings.as_ref().unwrap().port)?
                            .contains(&id.pid),
                        "Server lost ownership of the listening port"
                    );
                    if let Some(gib) = self.working_set_gib {
                        platform::working_set(id, gib)?;
                    }
                    self.status.state = "Running".into();
                    self.status.message =
                        if live.context > 0 && live.context != p.int("ContextSize") {
                            format!(
                                "Server context is {}, requested {}",
                                live.context,
                                p.int("ContextSize")
                            )
                        } else {
                            "Ready".into()
                        };
                    self.status.live = live;
                    store.value.startup_failed = false;
                    store.value.startup_recovery = None;
                    store.save()?;
                }
                Err(_) => {
                    if self.started.elapsed() > Duration::from_secs(300) {
                        bail!("Model did not become ready within five minutes");
                    }
                }
            }
        }
        Ok(())
    }
    pub fn stop(&mut self, store: &mut ConfigStore) -> Result<()> {
        if let Some(id) = &self.identity {
            if let Ok(current) = platform::identity(id.pid) {
                ensure!(
                    platform::same_identity(id, &current),
                    "Server ownership changed; no process was stopped"
                );
                platform::terminate(id)?;
            }
            if let Some(child) = &mut self.child {
                let _ = child.wait();
            }
        }
        self.child = None;
        self.job = None;
        self.identity = None;
        self.settings = None;
        self.status.state = "Stopped".into();
        self.status.pid = None;
        self.status.live = Live::default();
        self.status.message = "Stopped launcher-owned server".into();
        store.value.detached_server = None;
        store.value.startup_failed = false;
        store.value.startup_recovery = None;
        store.save()?;
        Ok(())
    }
    pub fn fail(&mut self, store: &mut ConfigStore, error: &str) -> Result<()> {
        let mut recovery = store.value.startup_recovery.clone().unwrap_or_default();
        if let Some(profile) = &self.status.profile {
            recovery.profile_id = profile.id.clone();
            recovery.runtime_id = profile.runtime_id.clone();
        }
        recovery.first_actionable_cause = redact(error, std::slice::from_ref(&store.value.api_key));
        self.stop(store)?;
        store.value.startup_failed = true;
        store.value.startup_recovery = Some(recovery);
        store.save()?;
        self.status.state = "Crashed".into();
        self.status.message = store
            .value
            .startup_recovery
            .as_ref()
            .unwrap()
            .first_actionable_cause
            .clone();
        Ok(())
    }
    pub fn detach(&mut self, store: &mut ConfigStore) -> Result<()> {
        if !self.active() {
            return Ok(());
        }
        if self.status.state != "Running" {
            return self.stop(store);
        }
        let id = self.identity.as_ref().unwrap();
        let current = platform::identity(id.pid)?;
        ensure!(
            platform::same_identity(id, &current),
            "Cannot detach a process with changed identity"
        );
        let s = self.settings.as_ref().unwrap();
        let p = self.status.profile.as_ref().unwrap();
        store.value.detached_server = Some(DetachedServer {
            process_id: id.pid,
            started_utc_ticks: id.started,
            port: s.port,
            profile_id: p.id.clone(),
            model_id: self.status.live.model_id.clone(),
            model_path: p.path.clone(),
            engine_path: id.exe.to_string_lossy().into(),
        });
        store.save()?;
        if let Some(job) = &mut self.job {
            job.detach()?;
        }
        self.job = None;
        self.child = None;
        self.identity = None;
        Ok(())
    }
    pub fn reconnect(&mut self, store: &mut ConfigStore) -> Result<bool> {
        let Some(marker) = store.value.detached_server.clone() else {
            return Ok(false);
        };
        let p = store
            .value
            .models
            .iter()
            .find(|p| p.id == marker.profile_id)
            .context("Detached profile no longer exists")?
            .clone();
        ensure!(
            marker.port == store.value.port
                && p.alias == marker.model_id
                && same_path(&p.path, &marker.model_path),
            "Detached settings no longer match; server was left alone"
        );
        let id = platform::identity(marker.process_id)?;
        ensure!(
            id.started == marker.started_utc_ticks
                && same_path(&id.exe.to_string_lossy(), &marker.engine_path),
            "Detached server identity changed; server was left alone"
        );
        ensure!(
            platform::port_owners(marker.port)?.contains(&id.pid),
            "Detached process does not own the selected port"
        );
        let live = read_live(&store.value)?;
        ensure!(
            live.model_id == p.alias
                && (live.model_path.is_empty() || same_path(&live.model_path, &p.path)),
            "Detached model identity changed"
        );
        self.status = Status {
            state: "Running".into(),
            message: "Reconnected to this launcher's verified server".into(),
            live,
            pid: Some(id.pid),
            profile: Some(p),
            logs: String::new(),
        };
        self.identity = Some(id);
        self.settings = Some(store.value.clone());
        Ok(true)
    }
    pub fn live_settings(&self) -> Option<&Settings> {
        self.settings.as_ref()
    }
}
pub fn same_path(a: &str, b: &str) -> bool {
    let canonical = |s: &str| {
        fs::canonicalize(s)
            .unwrap_or_else(|_| PathBuf::from(s))
            .to_string_lossy()
            .to_lowercase()
    };
    canonical(a) == canonical(b)
}
