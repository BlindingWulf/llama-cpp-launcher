use crate::{
    config::{ConfigStore, Profile, Settings, defaults},
    runtime::Live,
};
use anyhow::{Result, ensure};
use base64::Engine;
use serde_json::{Value, json};
use std::{path::Path, time::Duration};
pub fn qwen_configuration(s: &Settings, p: &Profile, engine: &Path, live: &Live) -> Value {
    let context = if live.context > 0 {
        live.context
    } else {
        p.int("ContextSize")
    };
    let model = if live.model_id.is_empty() {
        &p.alias
    } else {
        &live.model_id
    };
    let mut cfg = defaults();
    cfg.extend(p.options.clone());
    for (key, value) in [
        ("Model", json!(p.path)),
        ("ModelAlias", json!(model)),
        ("ContextSize", json!(context)),
        ("ModelDisplayName", json!(p.name)),
        ("LlamaServer", json!(engine)),
        ("Port", json!(s.port)),
        ("Host", json!(if s.lan { "0.0.0.0" } else { "127.0.0.1" })),
        ("LanAccess", json!(s.lan)),
        ("ApiKey", json!(s.api_key)),
        ("QwenSettings", json!(s.legacy_settings)),
        ("QwenDesktop", json!(s.legacy_desktop)),
        ("ActiveModelId", json!(p.id)),
        (
            "MtpEnabled",
            json!(
                p.acceleration != "Off"
                    && (Path::new(&p.draft_model).is_file() || p.boolean("MtpEnabled"))
            ),
        ),
    ] {
        cfg.insert(key.into(), value);
    }
    let mut selected = p.options.clone();
    selected.extend(serde_json::from_value::<std::collections::BTreeMap<String,Value>>(json!({"Id":p.id,"Model":p.path,"ModelAlias":model,"ContextSize":context,"DisplayName":p.name,"NativeContextLimit":context.max(p.int("NativeContextLimit"))})).unwrap());
    cfg.insert("Models".into(), json!([selected]));
    cfg.insert("BatchSize".into(), json!(1024));
    cfg.insert("UBatchSize".into(), json!(512));
    cfg.insert("Threads".into(), json!(p.int("Threads").clamp(1, 16)));
    cfg.insert(
        "MtpDraftMax".into(),
        json!(p.int("MtpDraftMax").clamp(1, 8)),
    );
    cfg.insert(
        "MaxOutputTokens".into(),
        json!(p.int("MaxOutputTokens").clamp(128, context)),
    );
    if !p.boolean("Thinking") {
        cfg.insert("PreserveThinking".into(), json!(false));
    }
    json!(cfg)
}
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}
fn powershell(script: &str) -> Result<String> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(
        script
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let exe = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    crate::platform::run(
        &exe,
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ],
        Duration::from_secs(60),
    )
}
pub fn sync_qwen(store: &mut ConfigStore, p: &Profile, exe: &Path, live: &Live) -> Result<()> {
    let s = &store.value;
    ensure!(
        Path::new(&s.legacy_common).is_file() && Path::new(&s.legacy_settings).is_file(),
        "Select the Qwen compatibility script and Qwen settings file in Network first"
    );
    let path = store
        .root
        .join(format!("qwen-sync-{}.json", uuid::Uuid::new_v4()));
    crate::config::atomic_json(&path, &qwen_configuration(s, p, exe, live), false)?;
    let script = format!(
        "$ErrorActionPreference='Stop'; try {{ . {}; $c=Get-Content -LiteralPath {} -Raw | ConvertFrom-Json; Sync-QwenCodeSettings -Config $c }} catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}",
        quote(&s.legacy_common),
        quote(&path.to_string_lossy())
    );
    let result = powershell(&script);
    let _ = std::fs::remove_file(path);
    result?;
    store.value.qwen_sync_signature = p.id.clone();
    store.save()?;
    Ok(())
}
pub fn shortcut() -> Result<()> {
    let exe = std::env::current_exe()?;
    powershell(&format!(
        "$ErrorActionPreference='Stop'; $s=New-Object -ComObject WScript.Shell; $l=$s.CreateShortcut([IO.Path]::Combine([Environment]::GetFolderPath('Desktop'),'llama.cpp Launcher Rust.lnk')); $l.TargetPath={}; $l.WorkingDirectory={}; $l.Save()",
        quote(&exe.to_string_lossy()),
        quote(&exe.parent().unwrap().to_string_lossy())
    ))?;
    Ok(())
}
pub fn configure_firewall(engine: &Path, port: u16) -> Result<()> {
    ensure!(
        port >= 1024
            && engine.is_file()
            && engine.file_name().is_some_and(|n| n == "llama-server.exe"),
        "Invalid firewall parameters"
    );
    powershell(&format!(
        "$ErrorActionPreference='Stop'; $p=New-Object -ComObject HNetCfg.FwPolicy2; try {{ $p.Rules.Remove('llama.cpp Launcher Rust (LocalSubnet)') }} catch {{}}; $r=New-Object -ComObject HNetCfg.FWRule; $r.Name='llama.cpp Launcher Rust (LocalSubnet)'; $r.ApplicationName={}; $r.Protocol=6; $r.LocalPorts='{}'; $r.RemoteAddresses='LocalSubnet'; $r.Direction=1; $r.Action=1; $r.Enabled=$true; $r.Profiles=7; $r.EdgeTraversal=$false; $p.Rules.Add($r)",
        quote(&engine.to_string_lossy()),
        port
    ))?;
    Ok(())
}
pub fn request_firewall(engine: &Path, port: u16) -> Result<()> {
    ensure!(
        port >= 1024
            && engine.is_file()
            && engine.file_name().is_some_and(|n| n == "llama-server.exe"),
        "Select an installed engine before configuring the firewall"
    );
    #[cfg(windows)]
    unsafe {
        use windows::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_HIDE},
            core::PCWSTR,
        };
        let exe = std::env::current_exe()?;
        let parameters = format!("--firewall \"{}\" {}", engine.to_string_lossy(), port);
        ensure!(
            !engine.to_string_lossy().contains('"'),
            "Invalid engine path"
        );
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let file = wide(&exe.to_string_lossy());
        let args = wide(&parameters);
        let verb = wide("runas");
        let result = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(args.as_ptr()),
            PCWSTR::null(),
            SW_HIDE,
        );
        ensure!(
            result.0 as usize > 32,
            "Administrator approval was cancelled or unavailable"
        );
    }
    Ok(())
}

pub fn lan_address() -> String {
    // A connected UDP socket selects the local route without sending any packets.
    std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("192.0.2.1:9")?;
            socket.local_addr()
        })
        .map(|address| address.ip().to_string())
        .unwrap_or_default()
}

pub fn open_path(path: &Path) -> Result<()> {
    ensure!(path.exists(), "The selected file or folder is missing");
    #[cfg(windows)]
    unsafe {
        use windows::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            core::PCWSTR,
        };
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let file = wide(&path.to_string_lossy());
        let verb = wide("open");
        let result = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        ensure!(
            result.0 as usize > 32,
            "Windows could not open the selected file or folder"
        );
    }
    Ok(())
}
