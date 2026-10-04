# llama.cpp Launcher 1.2.4

The native Rust rewrite is available in [rust/README.md](rust/README.md). It has a separate installer and settings directory, with background verification described in [rust/ACCEPTANCE.md](rust/ACCEPTANCE.md). The established C# 1.2.4 edition remains available alongside it.

A Windows application for running local GGUF models with llama.cpp. CPU, CUDA and Vulkan engines are included in the installer. Model files and vendor GPU drivers are separate.

## Install

Download `Setup.exe` from this repository's Releases and run it on Windows 10 22H2 or Windows 11 x64. See [installation instructions](docs/INSTALL.md). The application includes its .NET runtime; the installer includes the Microsoft Visual C++ prerequisite. The installer is unsigned.

Fresh installations have an empty model list, LAN access and automatic update checks disabled, and a new locally generated API key. Setup does not create firewall rules or configure another application. Existing settings on the target device are retained during upgrade. This repository contains no saved profiles, credentials, network configuration, models, logs, or private build history.

## Cache controls

K/V cache sliders and dropdowns remain editable when TurboQuant is enabled. Selecting an ordinary K/V value turns TurboQuant off and makes those ordinary values effective; the app displays the change. Save and restart a running server to apply it. Sliders support dragging, arrow keys, Home and End. Existing TurboQuant presets are retained for later use.

Dropdown arrows and borders keep their hover highlight until the pointer leaves, including after native repaints and option changes. The arrow area follows the native button rectangle and scales with DPI; the editable GPU field remains separate. `LlamaLauncher.exe --dropdown-test <output-directory>` tests all 16 dropdowns in three themes at five DPI configurations using live rendering. It needs an interactive Windows desktop. It sends hover messages directly to its own non-activating test windows without moving the mouse pointer.

## Models and clients

Add a GGUF, choose a context and start the model. Select the first shard for a split model and keep all shards together. The Network page copies the local API URL, API key and live model ID. LAN access requires explicit configuration.

The existing Qwen Code synchronization button requires an explicitly imported legacy compatibility script and Qwen settings path. Fresh Qwen Code installations can use the copied connection values. Legacy import is optional; the source uses a generic example path under `C:\Models`.

Speculative n-gram decoding is checked against the selected engine's advertised capabilities. MTP requires compatible model metadata and runtime support. Learned PLE tables are model weights, distinct from speculative n-gram decoding. Unknown future model layouts retain conservative estimates and settings; a future Qwen 4 27B requires a compatible runtime and testing with the actual model.

## Build

Use Windows x64, PowerShell 7 and internet access. `build.ps1` downloads the pinned .NET SDK, WiX and standard llama.cpp assets from `dependencies.lock.json`, verifies their hashes, builds into fresh staging directories, checks the payload allowlist and creates the installer. Dependencies, models, build outputs and local settings are ignored by Git.

The full distribution also includes a separately pinned experimental TurboQuant runtime targeting NVIDIA sm_120a. To reproduce that runtime, install Visual Studio 2022 Build Tools with the C++ toolchain, clone `https://github.com/TheTom/llama-cpp-turboquant` into `.private/turboquant-src`, check out commit `407f3237`, and run:

```powershell
pwsh -File scripts/Build-TurboQuantRuntime.ps1 -BootstrapCuda
pwsh -File build.ps1
```

The native script expects the documented Visual Studio Build Tools layout and uses the included lazy-PLE patch. Allow ample disk space for the native source, CUDA toolkit, compiler outputs and installer. Ordinary devices should use the standard bundled engine with supported models.

For an application-only build, install the SDK pinned in `dependencies.lock.json` and run:

```powershell
dotnet publish src/Launcher.csproj -c Release -r win-x64 --self-contained true -p:RestoreLockedMode=true -o publish
```

An application-only build needs a separately verified engine bundle to run inference. Run application checks with `LlamaLauncher.exe --self-test <output-directory>`; add `--render` for the UI matrix or `--generic` with a small `smollm2-test.gguf` fixture for CPU inference checks. Release validation covered 92 application checks and nine isolated installer lifecycle checks on Windows; different target hardware still needs testing.

## License

Launcher source is under the [MIT License](LICENSE). Third-party notices are in `licenses/` and are installed with the application.
