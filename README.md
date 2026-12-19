<div align="center">

# RecFrame

**Press `PrtSc`. Instant, razor-sharp screen recording for Windows.**  
567.5 KB native Rust recorder with zero-copy GPU NV12 pipeline, pure Sony-style 4-edge red frame, and H.264/HEVC Smart Quality VBR.

[Website](https://sysyqy.github.io/recframe/) · [Download v0.4.0](https://github.com/sysyqy/recframe/releases/tag/v0.4.0) · [简体中文](README.zh-CN.md)

</div>

<p align="center">
  <img src="web/assets/preview-hero.png" alt="RecFrame interactive site and pure red frame preview" width="100%">
</p>

<p align="center">
  <img src="web/assets/preview-viewfinder.png" alt="RecFrame viewfinder and alert settings" width="49%">
  <img src="web/assets/preview-settings.png" alt="RecFrame recording and encoding settings" width="49%">
</p>

## Highlights

- **567.5 KB single executable** — Compiled with `opt-level = "z"`, LTO, `panic = "abort"`, and `strip = true`. Portable ZIP is 316 KB, zero WebView or external runtime.
- **Pure Sony 4-edge red frame** — Four solid-color Win32 edge windows (`0 KB` full-screen bitmap), interruptible damping transitions, excluded from recordings via `WDA_EXCLUDEFROMCAPTURE`.
- **~39 MB private RAM, 0.2 MB idle WS** — 2-slot frame pool, explicit encoder release on stop, background Media Foundation warmup, and automatic working-set trimming.
- **Small & sharp text** — Default Quality VBR (`Q80`), CABAC, BT.709 color tags, optional hardware **H.265 / HEVC**, and explicit D3D11 `AutoProcessingMode = OFF`.
- **Zero accidental clicks or toast noise** — Left-clicking the tray opens **Settings**. Normal start, pause, and stop produce zero system popups or notification chimes.

## Pipeline

<p align="center">
  <img src="web/assets/architecture.svg" alt="RecFrame GPU NV12 encoding pipeline" width="100%">
</p>

## Benchmarks (v0.4.0)

| Preset (1080p) | EXE | Output | CPU (16T) | Private RAM | Handles | Post-stop WS |
| --- | --- | --- | --- | --- | --- | --- |
| H.264 Q80 · 60 FPS (10s) | `567.5 KB` | `4.48 MB` | `1.3%` | `39.69 MB` | `495` | `0.2 MB` |
| HEVC Q80 · 60 FPS (5s) | `567.5 KB` | `2.19 MB` | `0.66%` | `39.35 MB` | `482` | `0.2 MB` |
| H.264 Q80 · 120 FPS (3s) | `567.5 KB` | `2.97 MB` | `0.87%` | `39.99 MB` | `468` | `0.2 MB` |

## Comparison

| Feature | RecFrame v0.4.0 | Windows Built-in | WCap | OBS Studio |
| --- | --- | --- | --- | --- |
| Package size | **567.5 KB single exe** | OS component | Minimal portable | 100+ MB suite |
| Pure 4-edge red frame & Tally | **Built-in** | None | OS yellow border | None |
| Smart Quality VBR + HEVC | **Default Q80** | Fixed policy | Supported | Manual config |
| Disable driver auto-blur + BT.709 | **Built-in** | Not exposed | Version-dependent | Supported |
| Left-click tray & silent no-toast | **Built-in** | Standard toasts | Minimal | Manual config |
| Auto idle RAM trim | **On by default** | None | None | None |

## Quick Start

1. Download **`recframe-v0.4.0-windows-x64.zip`** from [Releases](https://github.com/sysyqy/recframe/releases/tag/v0.4.0), unzip, and run `recframe.exe`.
2. Press **`PrtSc`** to start / stop, **`Shift + PrtSc`** to pause / resume.
3. Left-click the tray icon for **Settings**; right-click for output folder (`C:\Recording`) or logs (`%LOCALAPPDATA%\RecFrame\logs\`).

```powershell
cargo test --workspace --locked
cargo build --release --locked
```

## Known Limits

- Measured on Windows 11 26300 (Ryzen 9 5900HX, RTX 3060 Laptop GPU, 1920×1080 @ 240 Hz, 125% scaling); multi-monitor mixed-DPI and Windows 10 physical devices need broader testing.
- `ffmpeg -f null -` may log occasional non-monotonic DTS warnings from Media Foundation VFR rounding; playback and full decode complete with zero errors.

## License

[GPL-3.0](LICENSE)
