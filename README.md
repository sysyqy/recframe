<div align="center">

# RecFrame

**567.5 KB. Press `PrtSc`. Instant, razor-sharp screen recording for Windows.**  
Ultra-compact native Rust recorder with zero-copy GPU NV12 pipeline, pure Sony-style 4-edge red frame, H.264/HEVC Smart Quality VBR, and ~39 MB private RAM.

[![Release](https://img.shields.io/github/v/release/sysyqy/recframe?style=flat-square&color=e8242c)](https://github.com/sysyqy/recframe/releases/latest)
[![Binary](https://img.shields.io/badge/EXE-567.5%20KB-1e1c19?style=flat-square)](#measured-benchmarks-2026-12-19--v040)
[![Platform](https://img.shields.io/badge/Windows-10%202004%2B%20%7C%2011%20x64-0078d4?style=flat-square)](#)
[![License](https://img.shields.io/github/license/sysyqy/recframe?style=flat-square&color=475569)](LICENSE)
[![Website](https://img.shields.io/badge/Interactive%20Site-Pages-121110?style=flat-square)](https://sysyqy.github.io/recframe/)

[Interactive Site](https://sysyqy.github.io/recframe/) · [Download Portable ZIP](https://github.com/sysyqy/recframe/releases/tag/v0.4.0) · [简体中文](README.zh-CN.md)

</div>

---

<p align="center">
  <img src="web/assets/preview-viewfinder.png" alt="RecFrame v0.4.0 Sony pure red rectangular frame preview" width="49%">
  <img src="web/assets/preview-settings.png" alt="RecFrame v0.4.0 native Win32 recording settings preview" width="49%">
</p>

## Why RecFrame?

Built to feel invisible compared to built-in Windows recording and bloated capture suites:

- **567.5 KB single executable** — Compiled with `opt-level = "z"`, LTO, `codegen-units = 1`, `panic = "abort"`, and `strip = true`. Portable ZIP, zero Electron/WebView, zero external runtime.
- **Pure Sony 4-edge red frame (0 KB bitmap)** — Four independent solid-color Win32 edge windows (`FillRect` + `LWA_ALPHA`) replace the full-screen DIBSection buffer. Interruptible exponential-damping expand/collapse and smooth red/amber/blue color transitions, excluded from recordings via `WDA_EXCLUDEFROMCAPTURE`.
- **~39 MB private RAM, 0.2 MB idle WS** — Tightened 2-slot capture buffer pool, explicit encoder `sink` drop right after stop, background Media Foundation warmup + trim, and automatic idle working-set trimming.
- **Small & razor-sharp text** — Default `Quality VBR (Q80)`, CABAC, 4 s GOP, full BT.709 color tags, optional hardware **H.265 / HEVC**, and explicit D3D11 `AutoProcessingMode = OFF` so code and UI text stay crisp.
- **Zero accidental click-to-record, zero toast noise** — Left-clicking the tray icon opens **Settings** (double-click trigger removed). Normal start/pause/stop show zero Windows popups and silence system sounds (`NIIF_NOSOUND`).

## Architecture

<p align="center">
  <img src="web/assets/architecture.svg" alt="RecFrame GPU zero-copy NV12 hardware encoding pipeline" width="100%">
</p>

---

## Measured Benchmarks (2026-12-19 · v0.4.0)

Test machine: Windows 11 26300, Ryzen 9 5900HX (8C/16T), RTX 3060 Laptop GPU, 1920×1080 @ 240 Hz (125% scaling), `release` build, hardware async D3D11 MFT verified in log.

| Version / Preset | EXE Size | File Size (1080p) | CPU (1-core / 16T) | Private RAM | Handles | Post-stop WS |
| --- | --- | --- | --- | --- | --- | --- |
| **v0.1.0** H.264 (10s, 60 FPS) | — | `21.6 MB` | 17–35% / ~1.5% | `361–366 MB` | — | `60.4 MB` |
| **v0.2.0** NV12 H.264 (10s, 60 FPS) | — | `8.59 MB` | 18.2% / `1.1%` | `50.30 MB` | — | `0.2 MB` |
| **v0.3.0** Q80 H.264 (10s, 60 FPS) | `1,021 KB` | `4.31 MB` | 16.7% / `1.0%` | `59.98 MB` | `689` | `0.3 MB` |
| **v0.4.0** Q80 H.264 (10s, 60 FPS) | **`567.5 KB`** | **`4.48 MB`** | `21.4%` / `1.3%` | **`39.69 MB`** | **`495`** | **`0.2 MB`** |
| **v0.4.0** Q80 HEVC (5s, 60 FPS) | **`567.5 KB`** | **`2.19 MB`** | **`10.6%`** / **`0.66%`** | **`39.35 MB`** | **`482`** | **`0.2 MB`** |
| **v0.4.0** Q80 H.264 (3s, 120 FPS) | **`567.5 KB`** | **`2.97 MB`** (`119.8 FPS`) | `13.9%` / `0.87%` | **`39.99 MB`** | **`468`** | **`0.2 MB`** |

*Single-run desktop captures vary with screen motion and GPU; every v0.4.0 take logged **0 dropped frames**, **0 errors**, and passed full `ffmpeg` decode verification.*

---

## Feature Comparison

Objective feature comparison based on publicly documented defaults (RecFrame is an independent Rust implementation):

| Feature | RecFrame v0.4.0 | Windows Built-in | WCap | OBS Studio |
| --- | --- | --- | --- | --- |
| Stack & size | **Rust · 567.5 KB EXE** | OS component | C · Minimal portable | C/C++ · 100+ MB suite |
| Pure Sony 4-edge red frame | **Built-in** (0 KB bitmap, interruptible) | None | None (OS yellow border) | None |
| Smart Quality VBR + HEVC | **Default Q80** + custom Mbps | Fixed policy | Supported | Supported (manual) |
| Disable driver auto-blur + BT.709 | **Built-in** | Not exposed | Version-dependent | Supported |
| Left-click tray opens settings | **Built-in** (no accidental record) | N/A | Minimal | Tray menu |
| Silent zero-toast normal recording | **Built-in** (`NIIF_NOSOUND`) | Standard toasts | Minimal | Manual |
| Auto idle RAM trim & cache cleanup | **On by default** (`→ 0.2 MB` WS) | None | Not built in | Not built in |

---

## Quick Start

1. Download **`recframe-v0.4.0-windows-x64.zip`** from [Releases](https://github.com/sysyqy/recframe/releases/tag/v0.4.0), unzip, and run `recframe.exe`.
2. Press **`PrtSc`** to start / stop recording, **`Shift + PrtSc`** to pause / resume.
3. Left-click the tray icon to open **Settings**; right-click for output folder (`C:\Recording` by default) or logs (`%LOCALAPPDATA%\RecFrame\logs\`).

### Build from Source

```powershell
cargo test --workspace --locked
cargo build --release --locked
```

### CLI Acceptance Test

```cmd
target\release\recframe.exe --record 10
```

---

## Known Limits

- Tested primarily on a single 1920×1080 240 Hz laptop display (125% scaling); multi-monitor mixed-DPI, protected DRM windows, and Windows 10 physical hardware still need wider community testing.
- `ffmpeg -f null -` may print occasional non-monotonic DTS warnings from Windows Media Foundation VFR rounding; playback and full decode complete with zero errors.
- Force-killing the process leaves written MP4 bytes without a finalized `moov` index; the next launch notifies you where the file was kept.

## License

[GPL-3.0](LICENSE)
