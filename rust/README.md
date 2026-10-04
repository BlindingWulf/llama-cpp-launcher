# llama.cpp Launcher Rust

Native Rust desktop rewrite of the launcher. llama.cpp remains the inference engine. Windows x64 is the supported release target. The C# 1.2.4 app remains available alongside it while the new UI is evaluated.

The Models, Advanced, Network, Logs and About pages provide GGUF inspection, profiles, context and cache controls, memory admission policies, CPU/CUDA/Vulkan selection, MTP plus n-gram speculation, an optional experimental TurboQuant runtime, Qwen Code integration, engine staging and rollback. Hover states use egui's persistent widget state, with headless tests that verify painted colors. Disk, hardware, engine probes and server health checks run in a background worker.

Fresh installs have no model profiles, no integration paths, LAN off, update checks off, and a new random API key. Settings live in `%LOCALAPPDATA%\LlamaLauncherRust`; they are excluded from the installer. Importing older launcher or Qwen launcher settings is an explicit action. The installer uses its own product identity and directory.

## Build

Install Rust 1.98.0 with the Windows MSVC toolchain and Visual Studio C++ Build Tools. From this folder run `cargo test --locked` and `pwsh -File Build.ps1`. Dependencies are locked in Cargo.lock. Build.ps1 verifies the pinned official engine ZIPs and VC redistributable from the parent dependencies.lock.json. WiX and its .NET SDK are build tools; the installed launcher is a Rust executable and has no .NET runtime dependency. An existing verified experimental runtime can be included with `-RuntimeRoot <runtime-folder>`. Build.ps1 rejects payloads containing the build user's profile/workspace paths, including assertion strings in native DLLs.

To rebuild the optional experimental runtime, run `pwsh -File scripts/Build-Experimental.ps1 -SourceRoot <pinned-turboquant-source> -ToolkitRoot <cuda-13.3-toolkit>`. The helper copies its inputs into a generic build cache outside user profiles, verifies the pinned revision and audits the resulting payload. Pass its reported RuntimeRoot to Build.ps1. That optional runtime currently targets NVIDIA sm_120a; other cards use the bundled engines.

`cargo test` never starts a native UI, calls OS input APIs or moves the real cursor. UI tests use in-memory egui pointer and keyboard events across three themes and five scale factors. Test state uses temporary directories. Tests must never automate the user's desktop. Real inference checks run the CPU engine hidden against a test GGUF, on an isolated port. Run `LlamaLauncherRust.exe --verify-inference <test.gguf> --data-dir <isolated-folder> --report <report.json> --app-root <published-folder>` to repeat that check.

## Architecture and privacy

- `config`: atomic settings, valid backup recovery, schema migrations and unknown-field preservation.
- `gguf`: bounded metadata/tensor inspection, complete split-model validation and evidence-based MTP detection.
- `arguments`: engine capability checks, exact cache settings, combined speculation and constrained custom sampling flags.
- `memory` / `hardware`: explicit memory policies, available RAM/VRAM and conservative treatment of unmeasured future architectures.
- `runtime` / `platform`: hidden processes, Windows jobs, port ownership, process creation time, readiness and reconnection.
- `engine`: hash-verified official downloads, safe ZIP extraction, offline manifests and staged rollback.
- `integration`: explicit Qwen compatibility bridge, shortcuts and local-subnet firewall configuration.
- `ui`: native egui views and a background command worker.

A healthy owned server can remain running after normal app close and reconnect on reopening. A launcher crash closes its Windows job and stops a newly launched server. Reconnected detached processes are stopped only after their creation time, executable, port and model identity match. The app leaves unrelated processes alone. Raw engine logs remain in the local settings folder and can include model paths; the Logs page redacts configured paths and API keys. Installer/source sharing excludes all settings and logs.

A future Qwen architecture can be inspected without relying on its filename. N-gram modes and MTP require support advertised by the selected engine. No launcher can guarantee support for an unreleased model; update llama.cpp when that architecture becomes available. Auto Optimize preserves unmeasured learned-table placement settings instead of assuming a memory-saving recipe.

This is a new UI implementation. Automated checks cover its controls and backend behavior; a manual usability pass and real large-model allocation tests remain useful before replacing the established app.

The GUI follows the original C# launcher: compact header, hardware summary, Model / Advanced / Network / Diagnostics / About tabs, paired cache sliders and dropdowns, two-column Model controls, and a persistent Start / Restart / Stop / Unload / Save footer. Segoe UI is loaded from Windows with a built-in fallback; no font file is redistributed.

Render the actual UI without opening a native window:

```powershell
cargo run --locked --example render_gui -- .test-output/gui-faithful
```

This renders all five pages and the narrow Model layout with synthetic fixtures. It never reads installed settings, detects hardware, discovers LAN addresses, or sends desktop input.
