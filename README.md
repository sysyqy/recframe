# RecFrame

Press a hotkey to record your screen. The MP4 is saved to the folder you picked.

> Status: V0.1.0 released (2026-12-18). A portable Windows 10 2004+ (x64) build: unzip and run `recframe.exe`. No installer yet.

- Release and checksums: <https://github.com/sysyqy/recframe/releases/tag/v0.1.0>
- Platform: Windows 10 version 2004 or later, x64
- License: GPL-3.0, see [LICENSE](LICENSE)
- Spec: [PROJECT_SPEC_V0.1.md](PROJECT_SPEC_V0.1.md)

## What it does

- Lives in the notification area. `PrtSc` starts or stops a recording, `Shift + PrtSc` pauses or resumes. Hotkeys can be changed in settings; when Windows or another program already owns one, RecFrame says it is not registered and lets you pick another combination.
- Target: the monitor under the mouse by default. Settings can ask every time (lists monitors and visible windows, and lets you drag a region) or reuse the last target.
- Countdown before recording: off (default), 3 or 5 seconds. Pressing the start hotkey during the countdown or while starting cancels or stops it.
- Frame rate: 30, 60 (default), 120, 240 FPS, or follow the monitor refresh rate.
- Resolution: native (default), 720p, 1080p, 1440p, 2160p, or a custom maximum width and height. Only scales down, keeps the aspect ratio and uses even dimensions.
- Audio: system sound on by default, microphone off by default. They are controlled separately, the microphone device can be chosen, and both are mixed into one AAC track.
- Recording border and control bar: a camera-monitor style REC frame, bar and timer with enter, pause, resume and end states; state changes can be interrupted by the next hotkey and follow the system "reduce motion" setting. Neither is written into the video by default: both are excluded with `WDA_EXCLUDEFROMCAPTURE`, and an element that cannot be excluded is hidden. Settings can record the border and the control bar into the video separately.
- Saving: `C:\Recording` by default, named `record_YYYYMMDD_HHMMSS.mp4`, finalized automatically on stop without a "Save as" dialog. Only a small marker lives in the `Cache` folder and only RecFrame's own marker is cleaned up.
- Failure handling: stops early and keeps a playable part when free disk space drops below 64 MB; finalizes on write errors, unwritable folders, sleep and shutdown/logoff. When the default folder is unwritable it falls back to `%LOCALAPPDATA%\RecFrame\Recording` and says so; a custom folder that is unwritable is reported as an error.
- Resources: nothing is captured and no encoder session is held while idle; capture, encoder, audio threads and buffers are released on stop. The optional "trim RecFrame idle memory" setting is off by default and only trims this process's working set after the recording and file are finished; no administrator rights are requested.
- The first run adds the program to the current user's startup items (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`); it can be turned off in settings, and turning it off and saving removes the entry right away.
- Tray menu: start/stop, pause/resume, settings, open output folder, open diagnostics log, exit.

## Usage

1. Download `recframe-v0.1.0-windows-x64.zip` from Releases, unzip and run `recframe.exe`; or build from source with `cargo build --release` and run `target\release\recframe.exe`.
2. Use `PrtSc` to start/stop and `Shift + PrtSc` to pause/resume, or right-click / double-click the tray icon.
3. Settings live in `%LOCALAPPDATA%\RecFrame\settings.ini`; logs are in `%LOCALAPPDATA%\RecFrame\logs\recframe.log` and `diagnostics.log`.

## Measured baseline (2026-12-17)

Test machine: Windows 11 Home 10.0.26300 (Chinese), AMD Ryzen 9 5900HX (8 cores, 16 threads), 15.4 GB RAM, NVIDIA GeForce RTX 3060 Laptop GPU with AMD Radeon integrated graphics (1920×1080 at 240 Hz, 125% scaling), rustc 1.100.1, release build.

Method: the in-app diagnostics log reads this process's CPU time, working set, private bytes, handles and I/O counters through `GetProcessTimes`, `GetProcessMemoryInfo` and `GetProcessIoCounters` (the same sources as Task Manager), sampling every 2 seconds while recording. Scenario: default settings, 1920×1080, 60 FPS, system audio on, microphone off, memory trim off, mostly static desktop, 10.25 seconds long.

| Stage | CPU | Working set | Private bytes | Handles |
| --- | --- | --- | --- | --- |
| About 4 s after launch | 31 ms total, about 0% | 10.9 MB | 2.5 MB | 171 |
| Idle until 45 s | 0.0% over the window | 12.5 MB | 2.7 MB | 199 |
| Settings window open | 4.2% at open, 0.0% idle | 17.9 MB | 3.3 MB | 246 |
| Recording (sample every 2 s) | 17%–35% (one core = 100%) | 303–384 MB | 361–366 MB | 863–867 |
| 5–10 s after stop | 0.0% | 60.4 MB | 17.4 MB | 505 |

- Output: 1920×1080, H.264 High 60 FPS, AAC 48 kHz stereo, 10.27 s, 616 frames, about 21.6 MB; checked with `ffprobe` and fully decoded by `ffmpeg` without errors.
- With "trim RecFrame idle memory" on: working set 299.1 MB → 0.3 MB (this process only).
- Also measured: 720p/30 FPS, custom 800×450/30 FPS, region 640×360/60 FPS, window 1426×732/60 FPS, 120 FPS (about 117 actual), 240 FPS (about 226 actual, about 19 MB/s), a 3-second pause in the middle (6.62 s output, audio/video track length difference 3.4 ms), a 3-second countdown and cancel, stopping while starting, automatic finalize on a sleep message, simulated low disk space, a forced process kill (file kept, notice on next launch), enabling and disabling the startup item, an occupied hotkey being reported and replaced, a 440 Hz test tone captured through loopback, and non-zero signal from a UGREEN USB microphone.
- These are single-run results on this machine and these settings, not a promise for other machines; comparisons with other tools need the same machine, display target, resolution, frame rate and encoder conditions.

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
