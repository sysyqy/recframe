# RECFrame

A light, fast, open-source screen recorder for Windows written in Rust: one hotkey to start, one to stop, a red frame shows exactly what is being recorded, and you get an MP4. Single portable exe, no installer, no account, no ads, low memory use, and the finished video can be copied to the clipboard as a file.

[Website](https://sysyqy.github.io/recframe/) · [Releases](https://github.com/sysyqy/recframe/releases) · [简体中文](README.zh-CN.md)

## What it does

- Press `PrtSc` to start recording, press it again to stop. `Pause` pauses and resumes.
- Draws a red frame around the recorded area so you can see what is being captured. The frame is hidden from the saved video by default.
- Records the whole monitor under the cursor by default; you can also pick a window or drag a region.
- Saves `RECFrame QY_YYYYMMDD_HHMMSS.mp4` into your chosen folder, copies the finished video file itself to the clipboard and shows a Windows notification (both optional).
- Logs each run to `%LOCALAPPDATA%\RECFrame\logs\RECFrame QY_YYYY-MM-DD.log`.

## Install and update

Download `RECFrame-vX.Y.Z-windows-x64.zip` (or the standalone `.exe`) from the releases page and run `RECFrame.exe`. Requires Windows 10 2004 or newer, x64.

RECFrame checks `update.json` from the latest GitHub release at startup and every 6 hours. Normal updates show a notice and can be turned off in settings. Critical updates (marked `force` in the manifest) ask whether to update, postpone, or quit; recording stays disabled until the update is installed. Local acceptance only: `RECFRAME_UPDATE_URL` overrides the manifest source; when unset, production behavior still uses the GitHub release URL.

Platforms: Windows is the current target. macOS and Linux are planned, not shipped.

## Settings

The settings window uses a grouped-card layout with four tabs: General, Hotkeys & timing, Picture, Sound & framing.

- General: output folder, autostart, install normal updates automatically, check for updates, release idle memory after recording, clear temporary cache after recording / clear cache, copy the finished video file to the clipboard, save notification.
- Hotkeys & timing: global hotkeys for start/stop and pause/resume with modifier keys, countdown before start, hold-to-confirm stop key: press once, 0.5 s, 1.0 s, or 1.5 s.
- Picture: recording target (full screen, choose window or region, reuse last choice) with a live thumbnail preview, FPS, resolution, custom size limit, video codec, cursor, bitrate.
- Sound & framing: sound style, system audio, microphone, microphone device, show border and timecode, play recording sounds, border thickness (thin 2 / normal 3.5 / thick 6 px, live preview follows the choice).
- Every single-choice setting uses one dropdown. Sound style offers Soft (default), Chime, Glass, Marimba, Tick, Pop and System; picking one plays a short preview. Changes are staged and applied with Save; saving keeps the settings window open so you can continue adjusting options. Changing the output folder or closing with unsaved edits opens a confirmation dialog. Config import has been removed.

## Numbers

Measured on Windows 11 x64, Ryzen 9 5900HX + RTX 3060 Laptop, 1920x1080@240Hz, 125% scaling, v0.6.0 release build (`-Z build-std=std,panic_abort -Z build-std-features=optimize_for_size`). Recording target is display 1. Output size varies with content; no fixed number is claimed.

| Metric | Value |
| --- | --- |
| Local v0.6.0 release build | 410,112 bytes (400.5 KB), single portable exe (down from 445,440 bytes / 435.0 KB) |
| Idle at startup (settings closed, 8 s sample) | private 3,600,384 bytes (3.43 MB), working set 10,690,560 bytes (10.2 MB), handles 374 |
| Start pipeline latency (`--record`, no cue wait) | 318 ms (30 FPS HEVC: dev 98 / enc 198 / cap 22 ms) · 460 ms (60 FPS H.264: dev 84 / enc 357 / cap 19 ms) |
| 1080p30 HEVC 8 Mbps (5 s on 240 Hz display) | 151 frames, **30.2 FPS** (ffprobe `30/1`), 0 dropped, 0 decode errors, 3.53 MB |
| 1080p60 H.264 smart VBR (5 s on 240 Hz display) | 295 frames, **60.2 FPS** (57 static-screen fills), 0 dropped, 0 decode errors, 6.28 MB |
| Working set trim after stop | 46.2 MB → 0.2 MB (30 FPS) · 48.7 MB → 0.2 MB (60 FPS) |

Both recordings passed `ffprobe` and full `ffmpeg -v error -f null -` decode with 0 errors. These numbers are from one machine and vary slightly between runs.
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

Apache-2.0, see `LICENSE` and `NOTICE`. "RECFrame" and the logo are trademarks of SYSYQY; see `NOTICE` for the trademark note. The app and website use native system fonts (no bundled font subsets).
