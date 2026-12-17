# RecFrame

Press a hotkey to record your screen. The MP4 is saved to the folder you picked.

> Status: V0.1 design stage. This repository holds the design spec only. No code, no runnable program.

- Platform: Windows 10 version 2004 or later, x64
- License: GPL-3.0 (LICENSE is added when the project goes public)
- Spec: [PROJECT_SPEC_V0.1.md](PROJECT_SPEC_V0.1.md)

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

## Not measured yet

Frame rate, CPU and memory use, startup time and installer size all wait for real measurements. Until then these numbers stay out of the README, release notes and website articles.

## Name

RecFrame is a working name. A public project with the same name already exists on GitHub: [fillin-inc/RecFrame](https://github.com/fillin-inc/RecFrame). The name is checked again before the project goes public.

## What is in this repository

- `PROJECT_SPEC_V0.1.md`: the V0.1 design spec
- `AGENTS.md`: rules for AI collaborators
- `README.md` / `README.zh-CN.md`: this file