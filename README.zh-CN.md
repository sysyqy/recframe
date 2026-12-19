<div align="center">

# RecFrame

**567.5 KB 单文件。按下 `PrtSc`，无感开录。**  
基于 Rust + Windows.Graphics.Capture + GPU NV12 的开源极轻录屏工具：纯直角索尼 4 边红框、可打断阻尼动效、智能画质 VBR、H.265/HEVC、约 39 MB 私有内存。

[![Release](https://img.shields.io/github/v/release/sysyqy/recframe?style=flat-square&color=e8242c)](https://github.com/sysyqy/recframe/releases/latest)
[![Binary](https://img.shields.io/badge/单文件-567.5%20KB-1e1c19?style=flat-square)](#实测数据2026-12-19--v040)
[![Platform](https://img.shields.io/badge/Windows-10%202004%2B%20%7C%2011%20x64-0078d4?style=flat-square)](#)
[![License](https://img.shields.io/github/license/sysyqy/recframe?style=flat-square&color=475569)](LICENSE)
[![Website](https://img.shields.io/badge/交互演示页-Pages-121110?style=flat-square)](https://sysyqy.github.io/recframe/)

[交互官网](https://sysyqy.github.io/recframe/) · [下载便携包 v0.4.0](https://github.com/sysyqy/recframe/releases/tag/v0.4.0) · [English](README.md)

</div>

---

<p align="center">
  <img src="web/assets/preview-viewfinder.png" alt="RecFrame v0.4.0 纯直角索尼红框与外观设置预览" width="49%">
  <img src="web/assets/preview-settings.png" alt="RecFrame v0.4.0 原生 Win32 录制与编码设置预览" width="49%">
</p>

## 为什么做 RecFrame？

不想忍受系统录屏的笨重、臃肿或发糊，也不需要 OBS 那么庞大的控制台：

- **567.5 KB 极致单文件**：开启 `opt-level = "z"`、LTO、`codegen-units = 1`、`panic = "abort"` 与 `strip = true`，绿色解压即用，无 Electron/WebView，无第三方运行时。
- **纯直角索尼 4 边红框（0 KB 位图缓存）**：用 4 条独立纯色 Win32 边缘窗口（`FillRect` + `LWA_ALPHA`）取代全屏 DIBSection 位图；支持可随时打断的指数阻尼展开/收束及红/琥珀/蓝状态色平滑过渡，默认通过 `WDA_EXCLUDEFROMCAPTURE` 排除在录像之外。
- **约 39 MB 私有内存，待机 0.2 MB 工作集**：收紧采集缓冲池至 2 槽、停录即显式 `drop(sink)` 释放编码器、后台预热 Media Foundation 后自动修剪工作集，句柄数较 v0.3.0 再降约 30%。
- **成片小、文字不发糊**：默认智能画质 VBR（Q80）+ CABAC + 4s GOP + BT.709 完整色彩标记，可选硬件 **H.265 / HEVC**；显式禁用 GPU 驱动 `AutoProcessingMode`，代码与 UI 细字清晰锐利。
- **点击托盘开设置、零误触零打扰**：左键单击托盘直接打开设置（移除双击开录）；正常开始/暂停/停止零气泡弹窗、静音系统通知（`NIIF_NOSOUND`），仅保留纯内存合成微提示音。

## 管线原理

<p align="center">
  <img src="web/assets/architecture.svg" alt="RecFrame GPU 零拷贝 NV12 硬件编码管线原理图" width="100%">
</p>

---

## 实测数据（2026-12-19 · v0.4.0）

测试环境：Windows 11 26300、Ryzen 9 5900HX（8C16T）、RTX 3060 Laptop GPU、1920×1080 @ 240 Hz（125% 缩放），`release` 构建，日志确认 `D3D11硬件=是，异步MFT`。

| 版本 / 配置 | EXE 体积 | 文件大小 | CPU（单核 / 16T 整机） | 私有内存 | 句柄数 | 录后工作集 |
| --- | --- | --- | --- | --- | --- | --- |
| **v0.1.0** H.264（10s · 60 FPS） | — | `21.6 MB` | 17–35% / ~1.5% | `361–366 MB` | — | `60.4 MB` |
| **v0.2.0** NV12 H.264（10s · 60 FPS） | — | `8.59 MB` | 18.2% / `1.1%` | `50.30 MB` | — | `0.2 MB` |
| **v0.3.0** Q80 H.264（10s · 60 FPS） | `1,021 KB` | `4.31 MB` | 16.7% / `1.0%` | `59.98 MB` | `689` | `0.3 MB` |
| **v0.4.0** Q80 H.264（10s · 60 FPS） | **`567.5 KB`** | **`4.48 MB`** | `21.4%` / `1.3%` | **`39.69 MB`** | **`495`** | **`0.2 MB`** |
| **v0.4.0** Q80 HEVC（5s · 60 FPS） | **`567.5 KB`** | **`2.19 MB`** | **`10.6%`** / **`0.66%`** | **`39.35 MB`** | **`482`** | **`0.2 MB`** |
| **v0.4.0** Q80 H.264（3s · 120 FPS） | **`567.5 KB`** | **`2.97 MB`**（`119.8 FPS`） | `13.9%` / `0.87%` | **`39.99 MB`** | **`468`** | **`0.2 MB`** |

*单次桌面实测会随画面动态与显卡不同有所波动；三组 v0.4.0 样本均 **0 丢帧、0 错误**，且 `ffmpeg` 全片解码通过。*

---

## 横向对比（公开默认特性）

RecFrame 为独立 Rust 实现，以下对比仅基于公开文档与默认行为：

| 维度 | RecFrame v0.4.0 | Windows 自带录屏 | WCap | OBS Studio |
| --- | --- | --- | --- | --- |
| 技术栈与体积 | **Rust · 567.5 KB 单文件** | 系统组件 | C · 极简便携 | C/C++ · 百 MB 级套装 |
| 纯直角索尼红框 | **内置**（0 KB 位图 · 可打断） | 无 | 无（系统黄边） | 无 |
| 智能画质 VBR + HEVC | **默认 Q80** + 自定义码率 | 固定策略 | 支持 | 支持（需手动调参） |
| 禁用驱动柔化 + BT.709 | **默认内置** | 不可控 | 视版本实现 | 支持 |
| 左键托盘无误触 | **默认开设置** | — | 极简热键 | 托盘菜单 |
| 正常态零气泡静音提示 | **内置**（`NIIF_NOSOUND`） | 常规系统通知 | 极简 | 需手动 |
| 录后自动修剪内存 / 缓存 | **默认开启**（→ `0.2 MB`） | 无 | 无内置选项 | 无 |

---

## 快速使用

1. 从 [Releases](https://github.com/sysyqy/recframe/releases/tag/v0.4.0) 下载 `recframe-v0.4.0-windows-x64.zip`，解压运行 `recframe.exe`。
2. **`PrtSc`** 开始或结束录制，**`Shift + PrtSc`** 暂停或继续。
3. 左键单击托盘图标打开设置；右键打开输出目录（默认 `C:\Recording`）与诊断日志（`%LOCALAPPDATA%\RecFrame\logs\`）。

### 源码构建

```powershell
cargo test --workspace --locked
cargo build --release --locked
```

---

## 已知限制

- 主要在单显示器（1920×1080 @ 240 Hz，125% 缩放）实测；多屏混合缩放、受保护窗口与 Windows 10 实机路径仍待更多反馈。
- `ffmpeg -f null -` 校验时可能输出 Media Foundation VFR 舍入导致的非单调 DTS 警告，不影响正常播放与完整解码。
- 强杀进程会导致 MP4 缺少末尾索引，下次启动会提醒文件位置。

## 许可

[GPL-3.0](LICENSE)
