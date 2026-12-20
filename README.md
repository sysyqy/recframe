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
- Every single-choice setting uses one dropdown. Sound style offers Soft (default), Chime, Glass, Marimba, Tick, Pop and System; picking one plays a short preview. Changes are staged and applied with Save; the Save button only appears after something changes. Changing the output folder or closing with unsaved edits opens a confirmation dialog. Config import has been removed.

## Numbers

Measured on Windows 11 x64, Ryzen 9 5900HX + RTX 3060 Laptop, 1920x1080@240Hz, 125% scaling, v0.5.9 release build. Recording target is display 1 at 1080p60, H.264 smart quality. Output size varies with content; no fixed number is claimed.

| Metric | Value |
| --- | --- |
| Local round-4g release build | 437,760 bytes, single portable exe; the previously published website asset remains the old 0.5.9 build |
| Idle at startup (settings closed) | working set 19,709,952 bytes, private 4,358,144 bytes, handles 399 |
| Settings window open | working set 31,281,152 bytes, private 10,493,952 bytes, handles 426 |
| Peak while recording (1080p60, configured target) | working set 91,406,336 bytes, private 72,503,296 bytes, handles 990; encoded dimensions/fps were not decoded by an external probe |
| After stop and finalize, 30 s (settings still open) | working set 57,307,136 bytes, private 15,159,296 bytes, handles 633 |
| After stop and finalize, 30 s (settings closed) | working set 6,430,720 bytes, private 9,740,288 bytes, handles 630 |

"After stop" means a sample 30 seconds after stopping; trim_memory=false in this run, so the working set was not trimmed. With settings closed, private memory is still 5,382,144 bytes above the idle baseline and there are 231 extra handles (147 of them are one-time EtwRegistration handles registered by system DLLs) — this memory/handle retention is not yet resolved. These numbers are from one machine and vary slightly between runs.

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

Apache-2.0, see `LICENSE` and `NOTICE`. "RECFrame" and the logo are trademarks of SYSYQY; see `NOTICE` for the trademark note. Bundled font subsets are under the SIL Open Font License 1.1 (see `assets/fonts/`).
