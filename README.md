<div align="center">

# RecFrame

**A lightweight, crisp Windows screen recorder.**  
567.5 KB single file, unzip and run. Small MP4s, sharp text, ~39 MB RAM while recording, zero popups.

[Live Site](https://sysyqy.github.io/recframe/) · [Download v0.4.5](https://github.com/sysyqy/recframe/releases/download/v0.4.5/recframe-v0.4.5-windows-x64.zip) · [简体中文](README.zh-CN.md)

</div>

<p align="center">
  <img src="web/assets/preview-hero.png" alt="RecFrame preview" width="100%">
</p>

<p align="center">
  <img src="web/assets/preview-viewfinder.png" alt="RecFrame viewfinder settings" width="49%">
  <img src="web/assets/preview-settings.png" alt="RecFrame recording settings" width="49%">
</p>

## What it fixes

- **Huge, blurry recordings** — Uses Quality VBR (`Q80`) + optional hardware HEVC and disables D3D11 driver auto-blur with full BT.709 color tags. 10 s of 1080p60 is `4.48 MB` (5 s HEVC is `2.19 MB`) with crisp small text.
- **Heavy recorders eating RAM** — `567.5 KB` native Rust exe, no WebView or extra runtime. Uses ~`39 MB` private RAM while recording and trims back to `0.2 MB` once stopped.
- **Unclear state or ruined clips** — Pure rectangular 4-edge red border lights up immediately on `PrtSc`, turns amber on pause, and stays excluded from the saved MP4 by default.
- **Annoying toasts & misclicks** — Left-clicking the tray opens Settings instead of accidentally recording. Start, pause, and save run silently with no system balloons or notification sounds.

## Pipeline

<p align="center">
  <img src="web/assets/architecture.svg" alt="RecFrame encoding pipeline" width="100%">
</p>

## Comparison

| Item | RecFrame v0.4.5 | Windows Built-in | WCap | OBS Studio | QQ Screen Recorder |
| --- | --- | --- | --- | --- |
| Size | **567.5 KB exe** | OS component | Minimal portable | 100+ MB install | Bundled with QQ, hundreds of MB |
| Recording indicator | **4-edge red border + timer** | Floating bar | OS yellow border | None |
| Small sharp video | **Default Q80 + HEVC** | Fixed policy | Supported | Manual tuning |
| Disable driver blur | **Built-in** | Not exposed | Version-dependent | Supported |
| Silent & no misclick | **No toasts · left-click opens settings** | System toasts | Basic hotkeys | Manual config |
| Auto RAM release | **On by default (`→ 0.2 MB`)** | None | None | None |

## Measured Numbers (v0.4.5)

| 1080p Preset | Output | CPU (16T) | Private RAM | Handles | Post-stop WS |
| --- | --- | --- | --- | --- | --- |
| H.264 Q80 · 60 FPS (10s) | `4.48 MB` | `1.3%` | `39.69 MB` | `495` | `0.2 MB` |
| HEVC Q80 · 60 FPS (5s) | `2.19 MB` | `0.66%` | `39.35 MB` | `482` | `0.2 MB` |
| H.264 Q80 · 120 FPS (3s) | `2.97 MB` | `0.87%` | `39.99 MB` | `468` | `0.2 MB` |

## Changelog

### v0.4.5 (2026-12-19)
- Fixed playback stutter in recordings: removed the 5 FPS static heartbeat; output is strict constant frame rate with no 200 ms PTS gaps.
- Recording: 1080p60 test after fix has uniform 16.7 ms frame spacing (max gap 16.7 ms) and zero dropped frames.
- Settings page: cleaner sans-serif font, brand icon matches the site, clicking the brand opens the site.
- Hotkeys can be recorded directly with any key + modifiers, with live duplicate/occupied checks.
- Countdown is configurable 1-60 s; bitrate shows an estimated MB/min for the current settings.
- Animated toggle knob and fixed page-switch flicker; unified custom controls.

### v0.4.0 (2026-12-19)
- Single exe down to 567.5 KB; four crisp red edges with interruptible animation; left click opens settings only.

### v0.3.0 (2026-12-19)
- Smart VBR (Q80) default with optional HEVC and driver sharpening disabled.

### v0.2.0 (2026-12-18)
- GPU NV12 conversion, bitrate/cursor options, automatic idle memory and cache trim.

### v0.1.0 (2026-12-18)
- Initial release: tray, PrtSc start/stop, Shift+PrtSc pause/resume, region capture and system/mic audio.

## Use it

1. Download [recframe-v0.4.5-windows-x64.zip](https://github.com/sysyqy/recframe/releases/download/v0.4.5/recframe-v0.4.5-windows-x64.zip) (or browse [Releases & checksums](https://github.com/sysyqy/recframe/releases/tag/v0.4.5)), unzip, and run `recframe.exe`.
2. **`PrtSc`** starts or stops, **`Shift + PrtSc`** pauses or resumes.
3. Left-click the tray icon for **Settings**; right-click for output folder (`C:\Recording`) or logs (`%LOCALAPPDATA%\RecFrame\logs\`).

```powershell
cargo test --workspace --locked
cargo build --release --locked
```

## Notes

- Tested on Windows 11 26300 (Ryzen 9 5900HX, RTX 3060 Laptop GPU, 1920×1080 @ 240 Hz, 125% scaling). Multi-monitor mixed-DPI and Windows 10 physical devices still need broader testing.
- `ffmpeg -f null -` may print occasional non-monotonic DTS warnings from Media Foundation VFR rounding; playback and full decode pass with zero errors.

## License

[GPL-3.0](LICENSE)
