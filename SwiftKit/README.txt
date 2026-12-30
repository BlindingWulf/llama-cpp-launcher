SWIFT UPGRADE KIT    1.0    |    Windows 11 x64
Qwen4-35B-A3B NVFP4   +   Swift and Heretic projections

1. Extract the entire ZIP to a short local folder. Run SwiftUpgrade.exe.
2. Choose the original Qwen4-35B-A3B-NVFP4.basalt file. Leave 33 GiB
   free for the new file. Use NTFS or exFAT on a local SSD.
3. Select Upgrade. Verification reads the original once, then builds and
   reads back a separate model. You can close the window after cancelling.
   Resume with the same paths. Previous bytes are checked on every retry.
   To discard a partial result, remove only its .swift-part file.
4. Stop any other model server before starting the new one. Use in Launcher
   opens your installed LlamaLauncher in an isolated data folder under
   %LOCALAPPDATA%\SwiftUpgradeKit. Select Swift + Heretic and press Start.
   The stock profile is called Qwen4 Stock. Your normal launcher shortcut
   still opens your original settings. You can also use Add model and
   select the new .basalt directly in your normal launcher.
5. Start Basalt uses your installed Basalt 0.12.0 server and its existing
   local runtime. Wait for loading to finish. In Qwen Code, choose an
   OpenAI-compatible provider at http://127.0.0.1:8080/v1 with the model
   swift-heretic. The standalone config uses loopback only. The launcher
   may display its own local key. Use the value shown by the launcher.
   Stop the standalone server with Ctrl+C in its window. Do not run both
   servers at once. The standalone JSON beside the model uses absolute paths.

Both modes build identical weights. The standalone config uses MTP, INT8 KV,
one slot, dynamic vision, direct SSD n-gram reads and 1024 MiB VRAM reserve.
Try 8K if 32K runs short. Close other GPU-heavy apps. The launcher manages
its own drafting settings. The upgrade itself needs only built-in Windows
components. Inference uses your existing working engine and NVIDIA setup.
This unsigned utility never installs software or downloads anything.

Supported source SHA-256 (34,384,266,513 bytes)
09bc931b1a7b8e2544fcc2b9d8c567f72e778fd4b4cbad0d7c21f7a74e3d07c0
Older releases, altered files and partial downloads are rejected.

New model    Qwen4-Swift-Heretic-NVFP4.basalt (34,384,266,927 bytes)
The .sha256 sidecar records the full digest after section verification and
disk readback. Cancelled upgrades leave only temporary model data. If the
destination conflicts, move the conflicting file aside and retry. Roll back
by selecting stock. After stopping the server you can delete the hybrid and
its sidecars without affecting stock.

This hybrid reproduces the target dense_i8 byte for byte. The 152 changed
tensors include 130 attention projections and 22 shared-expert down
projections. All 40 layers remain. The stock calibration, IQ4_NL table,
tokenizer, vision, MTP, DFlash 2, output head and hyperconnections remain.
The metadata records the hybrid origin. This is a separate derivative.
No inference-quality, speed or GPU-memory result is claimed.
