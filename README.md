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

Measured on Windows 11 x64, Ryzen 9 5900HX + RTX 3060 Laptop, 1920x1080@240Hz, 125% scaling, v0.5.11 release build. Recording target is display 1 at 1080p60, H.264 smart quality. Output size varies with content; no fixed number is claimed.

| Metric | Value |
| --- | --- |
| Local v0.5.11 release build | 439,296 bytes, single portable exe |
| Idle at startup (settings closed) | working set 19,763,200 bytes, private 4,337,664 bytes, handles 388 |
| Settings window open | working set 31,293,440 bytes, private 10,493,952 bytes, handles 415 |
| Peak while recording (1080p60, settings still open) | working set 104,198,144 bytes, private 81,518,592 bytes, handles 976 |
| After stop and finalize, 30 s (settings still open) | working set 57,319,424 bytes, private 17,514,496 bytes, handles 605 |
| After stop and finalize, 30 s (settings closed) | working set 6,377,472 bytes, private 10,047,488 bytes, handles 601 |

Three consecutive 1080p60 recordings produced handles 625 → 600 → 605 after each 30 s sample, so handles did not grow linearly with recording count. With settings closed after the third run, private memory is still 5,709,824 bytes above the closed-settings idle baseline and handles are 213 higher (151 of them one-time EtwRegistration handles registered by system DLLs). No safe unreleased COM/D3D11/MF/WGC object was found; `HeapCompact` did not lower committed private bytes. This retention is not yet resolved and is reported as measured.

The three recordings were also probed externally with ffprobe/ffmpeg: 1920×1080 H.264 High plus AAC 48 kHz stereo, 254 / 319 / 286 frames, complete decode with no errors, average 58.4 / 55.6 / 55.2 FPS (60 FPS requested, not a locked 60). These numbers are from one machine and vary slightly between runs.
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
