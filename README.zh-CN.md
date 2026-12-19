<div align="center">

# RecFrame

**按下 `PrtSc`，即刻开录。**  
567.5 KB 原生 Rust Windows 录屏工具：GPU NV12 硬件直出、纯直角索尼 4 边红框、H.264/HEVC 智能画质与约 39 MB 录制内存。

[官网预览](https://sysyqy.github.io/recframe/) · [下载 v0.4.0](https://github.com/sysyqy/recframe/releases/tag/v0.4.0) · [English](README.md)

</div>

<p align="center">
  <img src="web/assets/preview-hero.png" alt="RecFrame 官网与纯直角红框预览" width="100%">
</p>

<p align="center">
  <img src="web/assets/preview-viewfinder.png" alt="RecFrame 取景与提示设置页" width="49%">
  <img src="web/assets/preview-settings.png" alt="RecFrame 录制与编码设置页" width="49%">
</p>

## 核心特性

- **567.5 KB 单文件**：开启 `opt-level = "z"`、LTO、`panic = "abort"` 与 `strip = true`，便携压缩包仅 316 KB，无 WebView 或额外运行时。
- **纯直角索尼 4 边红框**：4 条独立纯色 Win32 边缘窗口（`0 KB` 全屏位图），指数阻尼动效可随时打断，默认通过 `WDA_EXCLUDEFROMCAPTURE` 排除出画面。
- **约 39 MB 内存，待机 0.2 MB**：2 槽缓冲池、停录即释放编码器、后台预热 Media Foundation 并自动修剪工作集。
- **体积小、文字锐利**：默认智能画质 VBR（Q80）、CABAC、BT.709 色彩标记，可选硬件 **H.265 / HEVC**，显式禁用驱动 `AutoProcessingMode` 柔化。
- **零误触、零弹窗静音**：左键单击托盘直接开设置（移除双击开录）；正常启停无气泡弹窗、无系统“咚咚”提示音。

## 管线原理

<p align="center">
  <img src="web/assets/architecture.svg" alt="RecFrame GPU NV12 硬件编码管线" width="100%">
</p>

## 实测数据（v0.4.0）

| 配置（1080p） | EXE 体积 | 文件大小 | 整机 CPU（16T） | 私有内存 | 句柄数 | 录后工作集 |
| --- | --- | --- | --- | --- | --- | --- |
| H.264 Q80 · 60 FPS（10s） | `567.5 KB` | `4.48 MB` | `1.3%` | `39.69 MB` | `495` | `0.2 MB` |
| HEVC Q80 · 60 FPS（5s） | `567.5 KB` | `2.19 MB` | `0.66%` | `39.35 MB` | `482` | `0.2 MB` |
| H.264 Q80 · 120 FPS（3s） | `567.5 KB` | `2.97 MB` | `0.87%` | `39.99 MB` | `468` | `0.2 MB` |

## 横向对比

| 维度 | RecFrame v0.4.0 | Windows 自带 | WCap | OBS Studio |
| --- | --- | --- | --- | --- |
| 分发体积 | **567.5 KB 单文件** | 系统组件 | 极简便携 | 百 MB 级套装 |
| 纯直角红框与计时 | **内置** | 无 | 仅系统黄边 | 无 |
| 智能画质 VBR / HEVC | **默认 Q80** | 固定策略 | 支持 | 需手动配置 |
| 关闭驱动柔化与 BT.709 | **默认内置** | 不可控 | 视版本实现 | 支持 |
| 点击托盘防误触与静音 | **默认内置** | 常规系统通知 | 基础热键 | 需手动配置 |
| 录后自动释放内存 | **默认开启** | 无 | 无 | 无 |

## 快速开始

1. 从 [Releases](https://github.com/sysyqy/recframe/releases/tag/v0.4.0) 下载 `recframe-v0.4.0-windows-x64.zip`，解压运行 `recframe.exe`。
2. **`PrtSc`** 开始或结束，**`Shift + PrtSc`** 暂停或继续。
3. 左键单击托盘打开设置；右键打开输出目录（默认 `C:\Recording`）与日志（`%LOCALAPPDATA%\RecFrame\logs\`）。

```powershell
cargo test --workspace --locked
cargo build --release --locked
```

## 已知限制

- 实测环境为 Windows 11 26300（Ryzen 9 5900HX、RTX 3060 Laptop GPU、1920×1080 @ 240 Hz、125% 缩放）；多屏混合缩放与 Windows 10 实机仍待更多测试。
- `ffmpeg -f null -` 校验时可能输出 Media Foundation VFR 舍入导致的非单调 DTS 警告，不影响播放与全片解码。

## 许可

[GPL-3.0](LICENSE)
