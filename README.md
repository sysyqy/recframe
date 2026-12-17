# RecFrame

Press a hotkey to record your screen. The MP4 is saved to the folder you picked.

> Status: V0.1 in development. The Windows recorder core runs: tray hotkey, screen capture, system audio and MP4 output. Pause/resume, settings, countdown, the recording border and target selection are not built yet. There is no installer or release.

- Platform: Windows 10 version 2004 or later, x64
- License: GPL-3.0 (LICENSE is added when the project goes public)
- Spec: [PROJECT_SPEC_V0.1.md](PROJECT_SPEC_V0.1.md)
- Project page source: [`web/`](web/), deployed by `.github/workflows/deploy.yml` once the repository is public and Pages is enabled

## Planned controls

| Action | Key |
| --- | --- |
| Start / stop recording | PrtSc |
| Pause / resume | Shift + PrtSc |

Hotkeys can be changed in settings. When Windows or another app already owns a hotkey, the program says so instead of failing silently.

## Planned defaults

- Starts with Windows as a tray program; it only listens for hotkeys and never starts recording on its own
- Records the monitor the mouse is on
- 60 FPS
- System audio on, microphone off
- No countdown
- The recording border and control bar are not written into the video
- Files go to `C:\Recording` as `record_YYYYMMDD_HHMMSS.mp4`

## Development build

Windows 10 2004 or later (x64) and a Rust toolchain are required.

```text
cargo run --release -- --record 6
```

records the monitor under the mouse cursor for 6 seconds, saves the MP4 to `C:\Recording` and exits. Run without arguments to stay in the tray; `PrtSc` starts and stops a recording.

## Not measured yet

Frame rate, CPU and memory use, startup time and installer size all wait for real measurements. Until then these numbers stay out of the README, release notes and website articles.

## Name

RecFrame is a working name. A public project with the same name already exists on GitHub: [fillin-inc/RecFrame](https://github.com/fillin-inc/RecFrame). The name is checked again before the project goes public.

## What is in this repository

- `PROJECT_SPEC_V0.1.md`: the V0.1 design spec
- `AGENTS.md`: rules for AI collaborators
- `README.md` / `README.zh-CN.md`: this file
- `Cargo.toml`, `src/`, `crates/`: the V0.1 Windows implementation in Rust
- `web/`: source of the project page
