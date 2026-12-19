<div align="center">

# RecFrame

**按下 `PrtSc`，电影机取景质感极速录屏。**  
基于 Rust + Windows.Graphics.Capture + GPU NV12 的开源轻量录屏工具：智能画质 VBR、H.264/HEVC、锐利文字不发糊、录完自动释放内存。

[![Release](https://img.shields.io/github/v/release/sysyqy/recframe?style=flat-square&color=ff3b30)](https://github.com/sysyqy/recframe/releases/latest)
[![Platform](https://img.shields.io/badge/Windows-10%202004%2B%20%7C%2011%20x64-0078d4?style=flat-square)](#)
[![License](https://img.shields.io/github/license/sysyqy/recframe?style=flat-square&color=475569)](LICENSE)
[![Website](https://img.shields.io/badge/交互演示页-Pages-111318?style=flat-square)](https://sysyqy.github.io/recframe/)

[交互官网](https://sysyqy.github.io/recframe/) · [下载便携包 v0.3.0](https://github.com/sysyqy/recframe/releases/tag/v0.3.0) · [English](README.md)

</div>

---

## 核心亮点

- **体积小、文字锐利**：默认启用 `eAVEncCommonRateControlMode_Quality (Q80)` 智能画质 VBR、CABAC 与 4 秒关键帧间隔，并新增硬件 **H.265 / HEVC** 选项；显式禁用 GPU 驱动 `VideoProcessorSetStreamAutoProcessingMode` 并补全 BT.709 色彩元数据，消除桌面细字发糊。
- **按下即亮红框，告别 1 秒等待**：启动后后台异步预热 Media Foundation；按下快捷键主线程立即点亮极简电影机红框与右上角迷你 `REC 00:12` Tally 药丸，提示音与编码器初始化并行不串音。
- **零弹窗、零“咚咚”系统提示音**：正常开始/暂停/保存不再弹出 Windows 气泡，系统提示统一携带 `NIIF_NOSOUND`，仅在错误或异常警告时静音提示。
- **硬件安全与极低占用**：开启 D3D11 多线程保护，采用 COM 引用计数校验纹理池安全回收，修复 WASAPI 双路混音静音阻塞问题；默认开启录后自动修剪闲置工作集（`→ 0.2–0.3 MB`）与临时 `Cache` 清理（绝不删录像）。
- **全新清爽原生设置页**：去除冗余小灰字与沉重模板味，原生 Win32 界面支持自定义热键、目标选择（鼠标所在显示器/每次询问/沿用上次）、帧率（30/60/120/240/跟随刷新率）、分辨率、编码（`H.264`/`HEVC`）、码率（智能画质或 1–200 Mbps）、光标开关、系统音与麦克风混音及取景框排除。

---

## 实测对比（2026-12-19 · v0.3.0）

测试环境：Windows 11 26300、Ryzen 9 5900HX（8C16T）、RTX 3060 Laptop GPU、1920×1080 @ 240 Hz（125% 缩放），`release` 构建，日志确认 `D3D11硬件=是，异步MFT`。

| 版本 / 配置 | 文件大小 | 视频码率 | CPU（单核 / 16T 整机） | 私有内存 | 录后工作集 |
| --- | --- | --- | --- | --- | --- |
| **v0.1.0** H.264（10s · 60 FPS） | `21.6 MB` | ~17 Mbps | 17–35% / ~1.5% | `361–366 MB` | `60.4 MB` |
| **v0.2.0** NV12 H.264（10s · 60 FPS） | `8.59 MB` | `7.02 Mbps` | 18.2% / `1.1%` | `50.30 MB` | `0.2 MB` |
| **v0.3.0** 智能画质 H.264（10s · 60 FPS） | **`4.31 MB`** | **`3.41 Mbps`** | `16.7%` / **`1.0%`** | `59.98 MB` | **`0.3 MB`** |
| **v0.3.0** 智能画质 HEVC（5s · 60 FPS） | **`1.71 MB`**（折合 3.42 MB/10s*） | **`2.67 Mbps`** | **`10.3%`** / **`0.6%`** | **`46.65 MB`** | **`0.2 MB`** |
| **v0.3.0** 智能画质 H.264（3s · 120 FPS） | **`2.10 MB`** | ~5.6 Mbps | `24.8%` / `1.6%` | `56.27 MB` | **`0.2 MB`** |

*\*HEVC 10 秒数值按实测 5 秒比例折算；以上为单次桌面结果，不同设备与动态画面会有差异。全部 v0.3.0 样本均为 **0 丢帧、0 错误**，且 `ffmpeg` 全片解码通过。*

---

## 横向对比（客观公开特性）

RecFrame 为独立 Rust 实现，以下对比仅基于公开文档与默认功能：

| 维度 | RecFrame v0.3.0 | WCap | OBS Studio |
| --- | --- | --- | --- |
| 技术栈与体积 | Rust · 原生便携 zip | C · 极简托盘录屏 | C/C++ · 专业直播工作台 |
| 电影机红框 + 迷你 Tally | **内置**（默认排除出画面） | 无 | 无 |
| 智能画质 VBR + H.264/HEVC | **默认 Q80** + 自定义码率 | 支持 | 支持（需手动调参） |
| 关闭驱动柔化 + BT.709 元数据 | **默认内置** | 视版本实现 | 支持 |
| 防串音微提示音 | **内置**（纯内存合成） | 无 | 需配置/插件 |
| 正常态零气泡静音提示 | **内置**（`NIIF_NOSOUND`） | 极简 | 需手动 |
| 录后自动修剪内存 / 清理缓存 | **默认开启** | 无内置选项 | 无 |

---

## 快速使用

1. 从 [Releases](https://github.com/sysyqy/recframe/releases/tag/v0.3.0) 下载 `recframe-v0.3.0-windows-x64.zip`，解压运行 `recframe.exe`。
2. **`PrtSc`** 开始或结束录制，**`Shift + PrtSc`** 暂停或继续。
3. 右键托盘图标可打开设置、输出目录（默认 `C:\Recording`）和诊断日志（`%LOCALAPPDATA%\RecFrame\logs\`）。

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
