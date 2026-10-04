use crate::{
    config::{EXPERIMENTAL, Profile, atomic_json},
    hardware::Hardware,
    platform,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    time::Duration,
};
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct State {
    current: String,
    previous: String,
}
#[derive(Clone, Debug, Default)]
pub struct Probe {
    pub version: String,
    pub help: String,
    pub devices: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub hash: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub assets: Vec<Asset>,
}
pub struct Engines {
    pub app: PathBuf,
    pub data: PathBuf,
    state: State,
}
pub fn sha256(path: &Path) -> Result<String> {
    let mut input = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 1024 * 64];
    loop {
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}
pub fn safe_relative(name: &str) -> Result<PathBuf> {
    ensure!(
        !name.is_empty() && !name.contains([':', '\0']) && !name.starts_with(['/', '\\']),
        "Unsafe engine path"
    );
    let normalized = name.replace('\\', "/");
    ensure!(
        normalized
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".."),
        "Unsafe engine path"
    );
    let path = PathBuf::from(normalized);
    ensure!(
        path.components().all(|c| matches!(c, Component::Normal(_))),
        "Unsafe engine path"
    );
    Ok(path)
}
fn no_links(root: &Path, path: &Path) -> Result<()> {
    let mut current = root.to_path_buf();
    ensure!(
        !fs::symlink_metadata(&current)?.file_type().is_symlink(),
        "Engine links are not allowed"
    );
    for component in path.components() {
        current.push(component);
        let info = fs::symlink_metadata(&current)?;
        ensure!(
            !info.file_type().is_symlink(),
            "Engine links are not allowed"
        );
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                info.file_attributes() & 0x400 == 0,
                "Engine reparse points are not allowed"
            );
        }
    }
    Ok(())
}
impl Engines {
    pub fn new(app: PathBuf, data: PathBuf) -> Self {
        let mut state: State = fs::read(data.join("engine-state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !state.current.is_empty() && !Path::new(&state.current).is_dir() {
            state = State::default();
        }
        Self { app, data, state }
    }
    pub fn root(&self) -> PathBuf {
        if self.state.current.is_empty() {
            self.app.join("runtime/bundled")
        } else {
            PathBuf::from(&self.state.current)
        }
    }
    pub fn executable(&self, backend: &str, p: Option<&Profile>) -> PathBuf {
        let root = if p.is_some_and(|p| p.runtime_id == EXPERIMENTAL) {
            self.app.join("runtime/experimental/turboquant-cuda-b10726")
        } else {
            self.root()
        };
        let direct = root.join("llama-server.exe");
        if direct.is_file() {
            direct
        } else {
            root.join(backend.to_lowercase()).join("llama-server.exe")
        }
    }
    pub fn probe_path(exe: &Path) -> Result<Probe> {
        let run = |arg| platform::run(exe, &[arg], Duration::from_secs(25));
        Ok(Probe {
            version: run("--version")?,
            help: run("--help")?,
            devices: run("--list-devices")?,
        })
    }
    pub fn probe(&self, backend: &str, p: Option<&Profile>) -> Result<Probe> {
        Self::probe_path(&self.executable(backend, p))
    }
    pub fn resolve(&self, preference: &str, h: &Hardware, p: Option<&Profile>) -> Result<String> {
        ensure!(
            ["Auto", "CPU", "CUDA", "Vulkan"].contains(&preference),
            "Unknown backend"
        );
        if preference != "Auto" {
            self.probe(preference, p)?;
            return Ok(preference.into());
        }
        if h.gpus.iter().any(|g| g.vendor == "NVIDIA")
            && let Ok(probe) = self.probe("CUDA", p)
            && probe.devices.contains("CUDA0")
        {
            return Ok("CUDA".into());
        }
        if !h.gpus.is_empty()
            && let Ok(probe) = self.probe("Vulkan", p)
            && probe.devices.contains("Vulkan")
        {
            return Ok("Vulkan".into());
        }
        self.probe("CPU", p)?;
        Ok("CPU".into())
    }
    pub fn can_rollback(&self) -> bool {
        !self.state.previous.is_empty()
    }
    pub fn rollback(&mut self, backend: &str) -> Result<()> {
        ensure!(self.can_rollback(), "No previous engine bundle");
        let previous = PathBuf::from(&self.state.previous);
        Self::probe_path(
            &previous
                .join(backend.to_lowercase())
                .join("llama-server.exe"),
        )?;
        let next = State {
            current: self.state.previous.clone(),
            previous: self.state.current.clone(),
        };
        atomic_json(&self.data.join("engine-state.json"), &next, true)?;
        self.state = next;
        Ok(())
    }
    pub fn stage(&mut self, folder: &Path, backend: &str) -> Result<()> {
        let manifest: BTreeMap<String, String> =
            serde_json::from_slice(&fs::read(folder.join("manifest.json"))?)?;
        ensure!(
            !manifest.is_empty() && manifest.len() <= 2000,
            "Invalid engine manifest"
        );
        let target = self
            .data
            .join("engines")
            .join(uuid::Uuid::new_v4().simple().to_string());
        fs::create_dir_all(&target)?;
        let outcome = (|| -> Result<()> {
            let mut seen = HashSet::new();
            for (name, hash) in manifest {
                let relative = safe_relative(&name)?;
                ensure!(seen.insert(name.to_lowercase()), "Duplicate engine path");
                ensure!(
                    hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()),
                    "Invalid SHA-256"
                );
                no_links(folder, &relative)?;
                let source = folder.join(&relative);
                ensure!(
                    sha256(&source)?.eq_ignore_ascii_case(&hash),
                    "Engine SHA-256 mismatch: {name}"
                );
                let dest = target.join(&relative);
                fs::create_dir_all(dest.parent().unwrap())?;
                fs::copy(source, &dest)?;
                ensure!(
                    sha256(&dest)?.eq_ignore_ascii_case(&hash),
                    "Staged file mismatch"
                );
            }
            Self::probe_path(&target.join("cpu/llama-server.exe"))?;
            if backend != "CPU" {
                Self::probe_path(&target.join(backend.to_lowercase()).join("llama-server.exe"))?;
            }
            let next = State {
                current: target.to_string_lossy().into(),
                previous: self.root().to_string_lossy().into(),
            };
            atomic_json(&self.data.join("engine-state.json"), &next, true)?;
            self.state = next;
            Ok(())
        })();
        if outcome.is_err() {
            let _ = fs::remove_dir_all(&target);
        }
        outcome
    }
    pub fn check_update(&self) -> Result<Release> {
        let client = client()?;
        let value: serde_json::Value = client
            .get("https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=30")
            .send()?
            .error_for_status()?
            .json()?;
        for item in value.as_array().context("Invalid release list")? {
            if let Ok(release) = parse_release(item) {
                return Ok(release);
            }
        }
        bail!("No complete stable Windows x64 engine release with verified digests")
    }
    pub fn install_update(&mut self, release: &Release, backend: &str) -> Result<()> {
        let client = client()?;
        let item: serde_json::Value = client
            .get(format!(
                "https://api.github.com/repos/ggml-org/llama.cpp/releases/tags/{}",
                release.tag
            ))
            .send()?
            .error_for_status()?
            .json()?;
        ensure!(
            parse_release(&item)? == *release,
            "Release assets changed; check again"
        );
        let work = self.data.join(format!("update-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&work)?;
        let result = (|| -> Result<()> {
            let bundle = work.join("bundle");
            let mut manifest = BTreeMap::new();
            for asset in &release.assets {
                let archive_path = work.join(&asset.name);
                let mut response = client.get(&asset.url).send()?.error_for_status()?;
                let mut output = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&archive_path)?;
                let bytes =
                    std::io::copy(&mut response.by_ref().take(asset.size + 1), &mut output)?;
                output.sync_all()?;
                ensure!(
                    bytes == asset.size && sha256(&archive_path)?.eq_ignore_ascii_case(&asset.hash),
                    "Downloaded engine failed size/SHA-256 verification"
                );
                let backend = if asset.name.contains("cudart") || asset.name.contains("cuda") {
                    "cuda"
                } else if asset.name.contains("vulkan") {
                    "vulkan"
                } else {
                    "cpu"
                };
                let dest = bundle.join(backend);
                extract(&archive_path, &dest)?;
            }
            for backend in ["cpu", "cuda", "vulkan"] {
                let folder = bundle.join(backend);
                ensure!(
                    folder.join("llama-server.exe").is_file(),
                    "Incomplete runtime bundle"
                );
                for item in fs::read_dir(folder)? {
                    let item = item?;
                    if item.file_type()?.is_file() {
                        manifest.insert(
                            format!("{backend}/{}", item.file_name().to_string_lossy()),
                            sha256(&item.path())?,
                        );
                    }
                }
            }
            atomic_json(&bundle.join("manifest.json"), &manifest, false)?;
            self.stage(&bundle, backend)
        })();
        let _ = fs::remove_dir_all(work);
        result
    }
}
fn client() -> Result<reqwest::blocking::Client> {
    Ok(reqwest::blocking::Client::builder()
        .user_agent("LlamaLauncherRust/2.0")
        .timeout(Duration::from_secs(180))
        .build()?)
}
pub fn parse_release(v: &serde_json::Value) -> Result<Release> {
    ensure!(
        !v["draft"].as_bool().unwrap_or(true) && !v["prerelease"].as_bool().unwrap_or(true),
        "Nonstable release"
    );
    let tag = v["tag_name"].as_str().context("Missing tag")?;
    ensure!(
        tag.starts_with('b') && tag[1..].parse::<u32>().is_ok(),
        "Invalid build tag"
    );
    let url = v["html_url"].as_str().context("Missing release URL")?;
    ensure!(
        url.starts_with("https://github.com/ggml-org/llama.cpp/releases/tag/"),
        "Invalid release URL"
    );
    let all = v["assets"].as_array().context("Missing assets")?;
    let mut assets: Vec<Asset> = vec![];
    for kind in ["cpu", "cuda", "cudart", "vulkan"] {
        let a = all
            .iter()
            .find(|a| {
                let name = a["name"].as_str().unwrap_or("");
                match kind {
                    "cpu" => name == format!("llama-{tag}-bin-win-cpu-x64.zip"),
                    "vulkan" => name == format!("llama-{tag}-bin-win-vulkan-x64.zip"),
                    "cuda" => {
                        name.starts_with(&format!("llama-{tag}-bin-win-cuda-"))
                            && name.ends_with("-x64.zip")
                    }
                    _ => {
                        let prefix = format!("llama-{tag}-bin-win-cuda-");
                        assets
                            .get(1)
                            .and_then(|a| a.name.strip_prefix(&prefix))
                            .is_some_and(|suffix| {
                                name == format!("cudart-llama-bin-win-cuda-{suffix}")
                            })
                    }
                }
            })
            .context("Incomplete Windows assets")?;
        let name = a["name"].as_str().unwrap();
        safe_relative(name)?;
        let url = a["browser_download_url"]
            .as_str()
            .context("Missing asset URL")?;
        ensure!(
            url.starts_with("https://github.com/ggml-org/llama.cpp/releases/download/"),
            "Invalid asset origin"
        );
        let digest = a["digest"].as_str().context("Missing asset digest")?;
        let hash = digest.strip_prefix("sha256:").context("Missing SHA-256")?;
        ensure!(
            hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()),
            "Invalid digest"
        );
        let size = a["size"].as_u64().context("Missing size")?;
        ensure!(size > 0 && size <= 4_000_000_000, "Invalid asset size");
        assets.push(Asset {
            name: name.into(),
            url: url.into(),
            size,
            hash: hash.into(),
        });
    }
    Ok(Release {
        tag: tag.into(),
        url: url.into(),
        assets,
    })
}
pub fn extract(archive: &Path, dest: &Path) -> Result<()> {
    fs::create_dir_all(dest)?;
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    ensure!(zip.len() <= 2000, "Archive has too many files");
    let mut total = 0u64;
    let mut seen = HashSet::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().trim_end_matches('/').to_string();
        let relative = safe_relative(&name)?;
        ensure!(
            entry.unix_mode().unwrap_or(0) & 0xF000 != 0xA000,
            "Archive links are not allowed"
        );
        if entry.is_dir() {
            continue;
        }
        ensure!(seen.insert(name.to_lowercase()), "Duplicate archive path");
        total = total
            .checked_add(entry.size())
            .context("Archive size overflow")?;
        ensure!(total <= 8_000_000_000, "Archive is too large");
        if relative.components().count() != 1 {
            continue;
        }
        let lower = name.to_lowercase();
        if lower != "llama-server.exe" && !lower.ends_with(".dll") && !lower.starts_with("license")
        {
            continue;
        }
        let mut file = fs::File::create(dest.join(relative))?;
        let count = std::io::copy(&mut entry.by_ref().take(1_000_000_001), &mut file)?;
        ensure!(
            count == entry.size(),
            "Archive entry is truncated or too large"
        );
        file.flush()?;
    }
    Ok(())
}
