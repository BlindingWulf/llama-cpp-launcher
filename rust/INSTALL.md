# Install llama.cpp Launcher Rust

Run **LlamaLauncherRustInstaller.exe** on a Windows x64 device. The installer includes the Microsoft VC++ runtime prerequisite and bundled CPU, CUDA and Vulkan engines. Windows may request administrator approval for that shared prerequisite. The app itself installs for your user in `%LOCALAPPDATA%\Programs\LlamaLauncherRust` and appears as **llama.cpp Launcher Rust** in the Start menu.

Models and GPU drivers are separate. Add a GGUF on the Models page. Choose its backend, context, cache types and memory policy, then Start model. Ordinary K/V cache selection turns off a saved TurboQuant override. Advanced settings apply on the next start or **Apply & restart**. **Safe settings** saves a CPU placement profile with 4096 context and speculation off; start it explicitly.

Each install starts clean: no profiles or model paths, LAN off, automatic update checks off, and a new API key. It does not discover or import another install's settings. To move your own profiles deliberately, use **Import profiles** and confirm which settings are being imported. Never include `%LOCALAPPDATA%\LlamaLauncherRust` when sharing the installer.

The Rust edition has its own settings folder and installer identity and can coexist with version 1.2.4. Import does not claim ownership of an existing C# server. Stop that server in its original launcher or select a different port. This avoids stopping unrelated processes.

For Qwen Code, configure the compatibility script and Qwen settings path in Network (or explicitly import the existing Qwen schema 3 setup), start the model, and press **Add running model to Qwen Code**. Changed model or connection settings must be applied by restarting before synchronization. The integration uses the running model ID and actual context.

LAN requires an API key. Enable it explicitly, save, restart the model, and use the Windows Firewall button if needed. That rule is restricted to the local subnet. Fresh installations do not include anyone else's network configuration.

Engine updates are explicit in About. Official downloads require release SHA-256 digests, are extracted with path checks and probed before activation. Stop the current server before changing engines. Rollback restores the previous engine. Experimental TurboQuant is CUDA-specific, is separate from ordinary upstream updates, and the included build targets sm_120a hardware.

Closing a healthy launcher-owned server leaves inference running so reopening can reconnect. Use **Stop** to end it. Uninstall removes app files and shortcuts while preserving the local settings folder and your GGUFs. If no server is running and you want to reset the Rust edition, rename its local settings folder and reopen it.

The installer is unsigned. Source, checksums and validation notes accompany the private repository. Automated tests run in memory or hidden subprocesses and do not use the desktop mouse.
