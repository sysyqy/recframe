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

Four tabs: General, Hotkeys, Recording, Viewfinder and Sounds.

- Output folder, autostart, memory trim after recording, cache cleanup, clipboard copy, save notification, automatic updates, manual update check.
- Start/stop and pause hotkeys with modifier keys, countdown.
- FPS, resolution, codec, bitrate, cursor, system audio, microphone.
- Recording target: full screen, choose window/region, or reuse last choice.
- Stop key behavior: press once to toggle, or hold to confirm (off by default).
- Border thickness, sound style, sound test.
- Changing the output folder or closing with unsaved edits asks for confirmation.

## Numbers

Measured on v0.4.5 with default 1080p60 H.264 Q80, 10 s clip, on a 16-thread CPU at 1920x1080@240Hz, 125% scaling. Performance of v0.5.0 has not been re-measured.

| Metric | Value |
| --- | --- |
| Private memory while recording | 39.69 MB |
| Whole-machine CPU | 1.3% |
| Output file (10 s, 1080p60) | 4.48 MB |
| Private memory after stop | 0.2 MB |

"After stop" means the recording thread and encoder are released and trimming runs; it is not the whole process footprint.

## Build

```
cargo test --workspace
cargo build --release
```

Rust toolchain plus the Windows SDK (`rc.exe`) for the icon and version resource.

## License

Apache License 2.0, see `LICENSE` and `NOTICE`. "RECFrame", "RECFrame QY" and the logo belong to SYSYQY; see `NOTICE` for the trademark note.
