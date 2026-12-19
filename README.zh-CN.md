<div align="center">

# RecFrame

**轻量、清晰的 Windows 录屏工具。**  
单文件 567.5 KB，解压即用。录出来文件小、字不糊，录制约 39 MB 内存，全程零弹窗。

[官网](https://sysyqy.github.io/recframe/) · [直接下载 v0.4.5](https://github.com/sysyqy/recframe/releases/download/v0.4.5/recframe-v0.4.5-windows-x64.zip) · [English](README.md)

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
- **软件太重占内存** — 纯 Rust 单文件 `567.5 KB`，不套浏览器壳。录制私有内存约 `39 MB`，停录自动回落到 `0.2 MB`。
- **看不出在没在录、红框被录进视频** — 四边纯直角红框按下即亮，暂停平滑变琥珀色，默认不进入最终 MP4，也不挡鼠标点击。
- **弹窗“咚咚”吵、点图标误触** — 左键单击托盘直接开设置，不再误录。正常开始、暂停、保存全部无弹窗无系统提示音。

## 编码流程

<p align="center">
  <img src="web/assets/architecture.svg" alt="RecFrame 编码流程" width="100%">
</p>

## 对比

| 项目 | RecFrame v0.4.5 | Windows 自带 | WCap | OBS Studio | QQ 录屏 |
| --- | --- | --- | --- | --- |
| 安装包 / 体积 | **567.5 KB 单文件** | 系统组件 | 极简便携 | 百 MB 级安装 | 随 QQ 安装，数百 MB |
| 开录状态提醒 | **纯直角红框 + 计时** | 普通悬浮条 | 系统黄边 | 无 | 角落计时条 |
| 小体积不发糊 | **默认 Q80 + HEVC** | 固定策略 | 支持 | 需手动调参 | 固定档位 |
| 代码文字防柔化 | **默认关闭驱动柔化** | 不可调 | 视版本而定 | 支持 | 不可调 |
| 弹窗与防误触 | **零弹窗静音 · 左键只开设置** | 系统通知 | 基础热键 | 需手动设置 | 登录弹窗与推广提示 |
| 录完自动释放内存 | **默认开启（回 0.2 MB）** | 无 | 无 | 无 | 无 |

## 实测数据（v0.4.5）

| 1080p 配置 | 文件大小 | 整机 CPU（16T） | 私有内存 | 句柄数 | 停录后内存 |
| --- | --- | --- | --- | --- | --- |
| H.264 Q80 · 60 FPS（10s） | `4.48 MB` | `1.3%` | `39.69 MB` | `495` | `0.2 MB` |
| HEVC Q80 · 60 FPS（5s） | `2.19 MB` | `0.66%` | `39.35 MB` | `482` | `0.2 MB` |
| H.264 Q80 · 120 FPS（3s） | `2.97 MB` | `0.87%` | `39.99 MB` | `468` | `0.2 MB` |

## 更新日志

### v0.4.5（2026-12-19）
- 修复录屏文件播放卡顿：去掉静止画面 5 FPS 补帧，改为严格恒定帧率输出，静止段不再出现 200 ms 帧间隔。
- 设置页换用更清晰的无衬线字体，品牌图标与官网统一，左上角点击打开官网。
- 快捷键支持直接按键录制任意组合，实时检测开始/暂停重复与系统占用。
- 倒计时可自定义 1–60 秒；码率旁实时显示当前配置每分钟约多少 MB。
- 开关、页面切换与悬停加入过渡动画，修复切换页面闪烁；自定义分辨率、码率等统一控件样式。
- 官网换雪山背景图，下载区移到对比下方，日志改折叠，新增隐私声明。

### v0.4.0（2026-12-19）
- 单文件减到 567.5 KB，4 边纯直角红框且动画可随时打断。
- 左键托盘改为只开设置；录制内存降到 39.35–39.99 MB。

### v0.3.0（2026-12-19）
- 默认切到智能画质 VBR（Q80）和可选 HEVC，关闭驱动柔化消除文字发糊，正常录屏全程无弹窗无提示音。

### v0.2.0（2026-12-18）
- GPU 硬件 NV12 转换、码率与光标开关，默认录完自动修剪闲置内存和临时缓存。

### v0.1.0（2026-12-18）
- 首个版本：常驻托盘、PrtSc 启停、Shift + PrtSc 暂停恢复、框选录制和系统声音麦克风混音。

## 怎么用

1. 直接下载 [recframe-v0.4.5-windows-x64.zip](https://github.com/sysyqy/recframe/releases/download/v0.4.5/recframe-v0.4.5-windows-x64.zip)（也可查看 [历史版本与校验码](https://github.com/sysyqy/recframe/releases/tag/v0.4.5)），解压运行 `recframe.exe`。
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
