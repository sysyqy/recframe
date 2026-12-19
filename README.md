<div align="center">

# RecFrame

**Press `PrtSc`. Instant cinema-framed screen recording for Windows.**  
Lightweight native Rust recorder with GPU NV12 pipeline, Smart Quality VBR, H.264/HEVC, razor-sharp desktop text, and automatic memory trimming.

[![Release](https://img.shields.io/github/v/release/sysyqy/recframe?style=flat-square&color=ff3b30)](https://github.com/sysyqy/recframe/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%202004%2B%20%7C%2011%20x64-0078d4?style=flat-square)](#)
[![License](https://img.shields.io/github/license/sysyqy/recframe?style=flat-square&color=475569)](LICENSE)
[![Website](https://img.shields.io/badge/Interactive%20Demo-Pages-111318?style=flat-square)](https://sysyqy.github.io/recframe/)

[Interactive Site](https://sysyqy.github.io/recframe/) · [Download Portable ZIP](https://github.com/sysyqy/recframe/releases/tag/v0.3.0) · [简体中文](README.zh-CN.md)

</div>

---

## Why RecFrame?

Most lightweight Windows recorders either lack visual recording feedback or produce bloated, blurry H.264 files. **RecFrame** keeps the footprint tiny while tuning every stage for crisp desktop text, instant responsiveness, and zero annoyance:

- **Small & sharp (`Quality VBR + BT.709`)** — Default `eAVEncCommonRateControlMode_Quality (Q80)`, CABAC, 4 s GOP, full BT.709 color tags, and optional hardware **H.265 / HEVC**. Explicitly disables D3D11 driver `AutoProcessingMode` so text and code stay razor sharp.
- **Instant viewfinder response** — Media Foundation warms up in the background on launch; pressing `PrtSc` illuminates the minimal red corner viewfinder and compact top-right Tally pill (`REC 00:12`) immediately while the encoder spins up in parallel with the synthesized cue.
- **Zero Windows notification noise** — Normal start, pause, and save produce no intrusive toast popups or Windows "ding" sounds; system notifications are silenced (`NIIF_NOSOUND`) and reserved strictly for errors/warnings.
- **Hardware safe & ultra lean** — `ID3D11Multithread` protection, COM ref-counted texture pool recycling, non-blocking audio/video control channel, WASAPI dual-stream silence-safe mixing, and automatic idle working-set trimming (`→ 0.2–0.3 MB` after stop).
- **Clean native settings UI** — Neutral light industrial interface (no bloated Electron/WebView), covering output directory, custom hotkeys, target selection (monitor under mouse / ask / reuse last), FPS (30/60/120/240/follow refresh), resolution scaling, codec (`H.264` / `HEVC`), bitrate (`Quality VBR` or `1–200 Mbps`), cursor toggle, audio mix, and border/tally capture exclusion (`WDA_EXCLUDEFROMCAPTURE`).

---

## Measured Benchmarks (2026-12-19 · v0.3.0)

Test machine: Windows 11 26300, Ryzen 9 5900HX (8C/16T), RTX 3060 Laptop GPU, 1920×1080 @ 240 Hz (125% scaling), `release` build, hardware async D3D11 MFT verified in log.

| Version / Preset | File Size (1080p) | Video Bitrate | CPU (single-core / 16T) | Private Memory | Post-stop WS |
| --- | --- | --- | --- | --- | --- |
| **v0.1.0** H.264 (10s, 60 FPS) | `21.6 MB` | ~17 Mbps | 17–35% / ~1.5% | `361–366 MB` | `60.4 MB` |
| **v0.2.0** NV12 H.264 (10s, 60 FPS) | `8.59 MB` | `7.02 Mbps` | 18.2% / `1.1%` | `50.30 MB` | `0.2 MB` |
| **v0.3.0** Smart Q80 H.264 (10s, 60 FPS) | **`4.31 MB`** | **`3.41 Mbps`** | `16.7%` / **`1.0%`** | `59.98 MB` | **`0.3 MB`** |
| **v0.3.0** Smart Q80 HEVC (5s, 60 FPS) | **`1.71 MB`** (~3.42 MB/10s*) | **`2.67 Mbps`** | **`10.3%`** / **`0.6%`** | **`46.65 MB`** | **`0.2 MB`** |
| **v0.3.0** Smart Q80 H.264 (3s, 120 FPS) | **`2.10 MB`** | ~5.6 Mbps | `24.8%` / `1.6%` | `56.27 MB` | **`0.2 MB`** |

*\*10s HEVC figure is scaled linearly from the measured 5s take; single-run desktop results vary by GPU and motion. Every take above had **0 dropped frames**, **0 frame errors**, and passed full `ffmpeg` decode verification.*

---

## Feature Comparison

Objective feature comparison based on publicly documented capabilities (RecFrame is an independent Rust implementation):

| Feature | RecFrame v0.3.0 | WCap | OBS Studio |
| --- | --- | --- | --- |
| Stack & size | Rust · Native portable ZIP | C · Minimal tray recorder | C/C++ · Full studio suite |
| Cinema viewfinder & mini Tally | **Built-in** (excluded from MP4) | None | None |
| Smart Quality VBR + HEVC | **Default Q80** + custom Mbps | Supported | Supported (manual tuning) |
| Disable driver auto-blur + BT.709 | **Built-in** | Version-dependent | Supported |
| Synthesized start/pause/stop cues | **Built-in** (in-memory) | None | Plugin/manual |
| Silent zero-toast normal recording | **Built-in** (`NIIF_NOSOUND`) | Minimal | Manual |
| Auto idle memory trim & cache cleanup | **On by default** | Not built in | Not built in |

---

## Quick Start

1. Download **`recframe-v0.3.0-windows-x64.zip`** from [Releases](https://github.com/sysyqy/recframe/releases/tag/v0.3.0), unzip, and run `recframe.exe`.
2. Press **`PrtSc`** to start / stop recording, **`Shift + PrtSc`** to pause / resume.
3. Right-click the tray icon to open **Settings**, output folder (`C:\Recording` by default), or diagnostics logs (`%LOCALAPPDATA%\RecFrame\logs\`).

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
- `ffmpeg -f null -` may print a non-monotonic DTS warning from Windows Media Foundation's VFR packet rounding; playback and full decode complete with zero errors.
- Force-killing the process leaves written MP4 bytes without a finalized `moov` index; the next launch notifies you where the file was kept.

## License

[GPL-3.0](LICENSE)
