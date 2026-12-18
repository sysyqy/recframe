# RecFrame

Press a hotkey to record your screen. The MP4 is saved to the folder you picked.

> Status: V0.2.0 released (2026-12-18). A portable Windows 10 2004+ (x64) build: unzip and run `recframe.exe`. No installer yet.

- Release and checksums: <https://github.com/sysyqy/recframe/releases/tag/v0.2.0>
- Platform: Windows 10 version 2004 or later, x64
- License: GPL-3.0, see [LICENSE](LICENSE)
- Spec: [PROJECT_SPEC_V0.1.md](PROJECT_SPEC_V0.1.md)

## What it does

- Lives in the notification area. `PrtSc` starts or stops a recording, `Shift + PrtSc` pauses or resumes. Hotkeys can be changed in settings; when Windows or another program already owns one, RecFrame says it is not registered and lets you pick another combination.
- Target: the monitor under the mouse by default. Settings can ask every time (lists monitors and visible windows, and lets you drag a region) or reuse the last target.
- Countdown before recording: off (default), 3 or 5 seconds. Pressing the start hotkey during the countdown or while starting cancels or stops it.
- Frame rate: 30, 60 (default), 120, 240 FPS, or follow the monitor refresh rate.
- Resolution & bitrate: native (default), 720p, 1080p, 1440p, 2160p, or a custom maximum width and height (only scales down, keeps the aspect ratio and uses even dimensions); supports Auto bitrate, 8 / 16 / 32 / 50 Mbps presets, or custom 1–200 Mbps.
- Cursor & GPU pipeline: toggle mouse cursor capture (on by default); converts BGRA to NV12 on the GPU via `ID3D11VideoProcessor` with a fixed 18-slot texture pool, falling back to RGB32 if an encoder rejects NV12.
- Audio & sound cues: system sound on by default, microphone off by default. They are controlled separately, the microphone device can be chosen, and both are mixed into one AAC track. Built-in in-memory synthesized start/pause/resume/stop audio cues (toggleable and previewable in settings).
- Recording border and control bar: a Sony-cinema-monitor style red REC viewfinder frame, bar and timer (pure keyboard minimal UX, click-through) with enter, pause, resume and end states; state changes can be interrupted by the next hotkey and follow the system "reduce motion" setting. Neither is written into the video by default: both are excluded with `WDA_EXCLUDEFROMCAPTURE`, and an element that cannot be excluded is hidden. Settings can record the border and the control bar into the video separately.
- Saving: `C:\Recording` by default, named `record_YYYYMMDD_HHMMSS.mp4`, finalized automatically on stop without a "Save as" dialog. Temporary markers live in `Cache` and are automatically cleaned up on stop (never touching `.mp4` files).
- Failure handling: stops early and keeps a playable part when free disk space drops below 64 MB; finalizes on write errors, unwritable folders, sleep and shutdown/logoff. When the default folder is unwritable it falls back to `%LOCALAPPDATA%\RecFrame\Recording` and says so; a custom folder that is unwritable is reported as an error.
- Resources: nothing is captured and no encoder session is held while idle; capture, encoder, audio threads and buffers are released on stop. "Trim RecFrame idle memory" is enabled by default and only trims this process's working set after the recording and file are finished; no administrator rights are requested.
- The first run adds the program to the current user's startup items (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`); it can be turned off in settings, and turning it off and saving removes the entry right away.
- Tray menu: start/stop, pause/resume, settings, open output folder, open diagnostics log, exit.

## Usage

1. Download `recframe-v0.2.0-windows-x64.zip` from Releases, unzip and run `recframe.exe`; or build from source with `cargo build --release` and run `target\release\recframe.exe`.
2. Use `PrtSc` to start/stop and `Shift + PrtSc` to pause/resume, or right-click / double-click the tray icon.
3. Settings live in `%LOCALAPPDATA%\RecFrame\settings.ini`; logs are in `%LOCALAPPDATA%\RecFrame\logs\recframe.log` and `diagnostics.log`.

## Measured baseline (2026-12-18 · V0.2.0)

Test machine: Windows 11 Home 10.0.26300 (Chinese), AMD Ryzen 9 5900HX (8 cores, 16 threads), 15.4 GB RAM, NVIDIA GeForce RTX 3060 Laptop GPU with AMD Radeon integrated graphics (1920×1080 at 240 Hz, 125% scaling), rustc 1.100.1, release build.

Method: the in-app diagnostics log (`diagnostics.log`) reads this process's CPU time, working set, private bytes, handles and I/O counters through `GetProcessTimes`, `GetProcessMemoryInfo` and `GetProcessIoCounters` (the same sources as Task Manager). Scenario: V0.2.0 default settings (1920×1080, 60 FPS, GPU NV12 pipeline, Auto bitrate, cursor on, system audio on, microphone off, idle memory trim on, auto cache cleanup on), 9.99 s long.

| Stage / Metric | V0.2.0 measured | Compared to V0.1.0 |
| --- | --- | --- |
| At recording start | Working set `45.38 MB` · Private `26.48 MB` · Handles `785` | — |
| At 10 s stop (before → after trim) | Interval CPU `18.2%` (single-core scale, ~`1.1%` total across 16 threads) · Private `50.30 MB` · Working set `74.6 MB → 0.2 MB` · Handles `689` | Private bytes reduced from `313–394 MB` to `50.30 MB` (~84% lower) |
| Output MP4 (Auto bitrate) | 1920×1080, H.264 High (`yuv420p`), `60.0 FPS` actual, 599 frames, `0` dropped, AAC 48 kHz stereo 192 kbps, 9.99 s, `8.59 MB` (`9,007,993` bytes) | Hardware GPU NV12 conversion, zero dropped frames |
| Fixed bitrate + cursor off (2 s) | With `bitrate=8` and `record_cursor=false`: log confirmed `8.0 Mbps` and cursor off; 2.00 s, 121 frames, `0` dropped, `1.90 MB` | Supports 8 / 16 / 32 / 50 Mbps or custom 1–200 Mbps |

- These are single-run results on this machine and these settings, not a promise for other machines; comparisons with other tools need the same machine, display target, resolution, frame rate and encoder conditions.
- Earlier V0.1.0 scenario checks (720p/30 FPS, custom 800×450, region, window, 120/240 FPS, pause/resume, countdown cancel, sleep/low-disk/kill recovery, occupied hotkey replacement, loopback & USB mic) remain intact.

## Not verified / known limits

- Tested on one monitor only (1920×1080, 125% scaling, 240 Hz). Multiple monitors, mixed scaling, protected windows, a real Windows 10 machine and the encoder fallback when hardware encoding is unavailable were not tested.
- Hardware encoding was only verified as "the output decodes with the hardware flag enabled"; the actual encoder MFT was not confirmed, and the writer falls back to software encoding when a configuration fails.
- Files are large at 120/240 FPS; actual frame rate depends on the display refresh rate, GPU, encoder and disk, and the reported rate is what actually happened in that take.
- When the picture is static and few frames arrive, the latest frame is repeated on schedule to keep a constant frame rate and duration; logs and `--record` output report how many frames were repeats.
- After a forced kill or crash, the unfinished MP4 keeps the data already written but lacks its index and usually cannot be played as is; a marker in the cache folder makes the next launch point to the file.
- "Reuse last target" remembers monitors and regions across runs; a window target only lasts for the current run and falls back to the monitor under the mouse after a restart.
- Window capture uses the window size at start and does not follow later resizes.
- System sound and microphone packets are mixed with simple time alignment; there is no noise suppression, gain control or hot-plug handling.
- No installer, only a portable zip. Windows 7, macOS and Linux are outside V0.1.

## Development and checks

```text
cargo test --workspace
cargo run --release -- --record 6
```

`cargo test --workspace` covers settings round-trips, resolution math and hotkey conflict fallback. `--record 6` records the monitor under the mouse for 6 seconds using the settings file and prints output parameters, actual frame rate, repeated/dropped frames and notices for acceptance checks. Running without arguments stays in the tray.

## Name

RecFrame is a working name. A public project with the same name exists on GitHub: [fillin-inc/RecFrame](https://github.com/fillin-inc/RecFrame). Whether to rename can be checked again before a wider release.

## What is in this repository

- `PROJECT_SPEC_V0.1.md`: the V0.1 design spec
- `AGENTS.md`: rules for AI collaborators
- `README.md` / `README.zh-CN.md`: this file
- `LICENSE`: GPL-3.0 license text
- `Cargo.toml`, `build.rs`, `assets/`, `src/`, `crates/`: the V0.1 Windows implementation in Rust with icon and manifest resources
- `web/`: source of the project page, deployed by `.github/workflows/deploy.yml`
- `.github/workflows/ci.yml`: test and build check on Windows
- `.github/workflows/release-windows.yml`: builds and publishes the Windows x64 portable zip and checksums on `v*` tags
