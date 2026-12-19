<div align="center">

# RecFrame

**按一下 `PrtSc`，干净开录。**  
567.5 KB 单文件 Windows 录屏。文件小、文字不糊、录制约 39 MB 内存、全程零弹窗。

[官网](https://sysyqy.github.io/recframe/) · [直接下载 v0.4.0（316 KB）](https://github.com/sysyqy/recframe/releases/download/v0.4.0/recframe-v0.4.0-windows-x64.zip) · [English](README.md)

</div>

<p align="center">
  <img src="web/assets/preview-hero.png" alt="RecFrame 官网预览" width="100%">
</p>

<p align="center">
  <img src="web/assets/preview-viewfinder.png" alt="RecFrame 取景与提示设置" width="49%">
  <img src="web/assets/preview-settings.png" alt="RecFrame 录制设置" width="49%">
</p>

## 解决什么问题

- **录几秒就几十 MB、字还糊** — 默认智能画质 VBR（Q80）+ 可选硬件 HEVC，禁用显卡驱动自动柔化并补全 BT.709 色彩标记。1080p60 10 秒 `4.48 MB`、HEVC 5 秒 `2.19 MB`，代码和小字清楚。
- **软件太重占内存** — 纯 Rust 单文件 `567.5 KB`（压缩包 `316 KB`），不套浏览器壳。录制私有内存约 `39 MB`，停录自动回落到 `0.2 MB`。
- **看不出在没在录、红框被录进视频** — 四边纯直角红框按下即亮，暂停平滑变琥珀色，默认不进入最终 MP4，也不挡鼠标点击。
- **弹窗“咚咚”吵、点图标误触** — 左键单击托盘直接开设置，不再误录。正常开始、暂停、保存全部无弹窗无系统提示音。

## 编码流程

<p align="center">
  <img src="web/assets/architecture.svg" alt="RecFrame 编码流程" width="100%">
</p>

## 对比

| 项目 | RecFrame v0.4.0 | Windows 自带 | WCap | OBS Studio |
| --- | --- | --- | --- | --- |
| 安装包 / 体积 | **567.5 KB（压缩包 316 KB）** | 系统组件 | 极简便携 | 百 MB 级安装 |
| 开录状态提醒 | **纯直角红框 + 计时** | 普通悬浮条 | 系统黄边 | 无 |
| 小体积不发糊 | **默认 Q80 + HEVC** | 固定策略 | 支持 | 需手动调参 |
| 代码文字防柔化 | **默认关闭驱动柔化** | 不可调 | 视版本而定 | 支持 |
| 弹窗与防误触 | **零弹窗静音 · 左键只开设置** | 系统通知 | 基础热键 | 需手动设置 |
| 录完自动释放内存 | **默认开启（回 0.2 MB）** | 无 | 无 | 无 |

## 实测数据（v0.4.0）

| 1080p 配置 | 文件大小 | 整机 CPU（16T） | 私有内存 | 句柄数 | 停录后内存 |
| --- | --- | --- | --- | --- | --- |
| H.264 Q80 · 60 FPS（10s） | `4.48 MB` | `1.3%` | `39.69 MB` | `495` | `0.2 MB` |
| HEVC Q80 · 60 FPS（5s） | `2.19 MB` | `0.66%` | `39.35 MB` | `482` | `0.2 MB` |
| H.264 Q80 · 120 FPS（3s） | `2.97 MB` | `0.87%` | `39.99 MB` | `468` | `0.2 MB` |

## 怎么用

1. 直接下载 [recframe-v0.4.0-windows-x64.zip](https://github.com/sysyqy/recframe/releases/download/v0.4.0/recframe-v0.4.0-windows-x64.zip)（也可查看 [历史版本与校验码](https://github.com/sysyqy/recframe/releases/tag/v0.4.0)），解压运行 `recframe.exe`。
2. **`PrtSc`** 开始或结束，**`Shift + PrtSc`** 暂停或继续。
3. 左键单击托盘打开设置；右键打开输出目录（默认 `C:\Recording`）与日志（`%LOCALAPPDATA%\RecFrame\logs\`）。

```powershell
cargo test --workspace --locked
cargo build --release --locked
```

## 说明

- 实测环境：Windows 11 26300、Ryzen 9 5900HX、RTX 3060 Laptop GPU、1920×1080 @ 240 Hz（125% 缩放）；多屏混合缩放与 Windows 10 实机仍待更多测试。
- `ffmpeg -f null -` 校验时可能输出 Media Foundation VFR 舍入导致的非单调 DTS 警告，正常播放与全片解码均无错误。

## 许可

[GPL-3.0](LICENSE)
