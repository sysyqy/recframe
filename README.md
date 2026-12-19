# RECFrame QY

A screen recorder for Windows: one hotkey to start, one to stop, MP4 out. Single portable exe, no installer, no account, no ads.

[Website](https://sysyqy.github.io/recframe/) · [Releases](https://github.com/sysyqy/recframe/releases) · [简体中文](README.zh-CN.md)

## What it does

- Press `PrtSc` to start recording, press it again to stop. `Pause` pauses and resumes.
- Draws a red frame around the recorded area so you can see what is being captured. The frame is hidden from the saved video by default.
- Records the whole monitor under the cursor by default; you can also pick a window or drag a region.
- Saves `RECFrame QY_YYYYMMDD_HHMMSS.mp4` into your chosen folder, copies the file path to the clipboard and shows a Windows notification (both optional).
- Logs each run to `%LOCALAPPDATA%\RECFrame\logs\RECFrame QY_YYYY-MM-DD.log`.

## Install and update

Download `RECFrame-QY-vX.Y.Z-windows-x64.zip` from the releases page and run `RECFrame.exe`. Requires Windows 10 2004 or newer, x64.

RECFrame checks `update.json` from the latest GitHub release at startup and every 6 hours. Normal updates show a notice and can be turned off in settings. Critical updates (marked `force` in the manifest) ask whether to update, postpone, or quit; recording stays disabled until the update is installed.

Platforms: Windows is the current target. macOS and Linux are planned, not shipped.

## Settings

The settings window uses a grouped-card layout with four tabs: General, Hotkeys & Target, Picture & Sound, Viewfinder & Cues.

- General: output folder, autostart, release idle memory after recording, clear temporary cache, copy the video path to the clipboard, save notification, install normal updates automatically, check for updates.
- Hotkeys & Target: global hotkeys for start/stop and pause/resume with modifier keys, recording target (full screen, choose window or region, reuse last choice), countdown before start, hold-to-confirm stop key (off by default).
- Picture & Sound: FPS, resolution, custom limit, video codec, cursor, bitrate, system audio, microphone, microphone device, sound style.
- Viewfinder & Cues: show border and timecode, burn border/timecode into the video, play recording sounds, border thickness (thin 2 / normal 3.5 / thick 6 px, preview follows the choice).
- Every single-choice setting uses one dropdown that applies immediately. Sound style offers Soft (default), Chime, Glass, Marimba, Tick, Pop and System; picking one plays a short preview.
- Changing the output folder or closing with unsaved edits opens a confirmation dialog.

## Numbers

Measured at 1920x1080@240Hz, 125% scaling, 16-thread CPU, 1080p60 H.264 Q80. Output size varies with content; no fixed number is claimed.

| Metric | Value |
| --- | --- |
| Peak working set while recording | about 40 MB (39.69 MB measured on v0.4.5) |
| Whole-machine CPU | 1.3% |
| Output size | depends on content (default smart quality Q80 VBR) |
| After stop | working set and cache released (v0.5.3 log: 78 MB to 0.8 MB) |

"After stop" means the recording thread and encoder are released and trimming runs; it is not the whole process footprint.

## Build

```
cargo test --workspace
cargo build --release
```

Rust toolchain plus the Windows SDK (`rc.exe`) for the icon and version resource.

## Code signing policy

Free code signing provided by SignPath.io, certificate by SignPath Foundation.

- Committers and reviewers: [SYSYQY (@sysyqy)](https://github.com/sysyqy), repository owner and sole maintainer
- Approvers: [SYSYQY (@sysyqy)](https://github.com/sysyqy)
- Privacy policy: [web/privacy.html](web/privacy.html) and [PRIVACY.md](PRIVACY.md)
- Full policy: https://sysyqy.github.io/recframe/code-signing.html

## License

GPL-3.0-only, see `LICENSE` and `NOTICE`. "RECFrame", "RECFrame QY" and the logo belong to SYSYQY; see `NOTICE` for the trademark note.
