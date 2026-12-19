# RECFrame QY

Windows 录屏工具：按一下热键开始，再按一下结束，直接出 MP4。单文件绿色版，不用装，不要账号，没有广告。

[官网](https://sysyqy.github.io/recframe/) · [下载页](https://github.com/sysyqy/recframe/releases) · [English](README.md)

## 能做什么

- 按 `PrtSc` 开始录，再按一次结束；`Pause` 暂停、继续。
- 录制区域四边画红框，一眼看出正在录哪块。红框默认不进入成片。
- 默认录光标所在显示器；也可以列出窗口选一个，或拖框选区域。
- 保存为 `RECFrame QY_年月日_时分秒.mp4`，录完可把路径复制到剪贴板并弹 Windows 通知（都能关）。
- 每次运行写日志：`%LOCALAPPDATA%\RECFrame\logs\RECFrame QY_YYYY-MM-DD.log`。

## 安装与更新

到下载页取 `RECFrame-QY-vX.Y.Z-windows-x64.zip`，解压运行 `RECFrame.exe`。需要 Windows 10 2004 及以上，x64。

RECFrame 启动时和之后每 6 小时读取 GitHub 最新发行版里的 `update.json`。普通更新提示一次，可在设置里关掉自动安装。清单里标了 `force` 的紧急更新会问“立即更新 / 稍后 / 退出”，不更新时录制不可用，热键也不响应。

平台：目前只发布 Windows。macOS 和 Linux 在计划里，还没做出来。

## 设置项

四个分页：常规、快捷键、录制、取景与提示。

- 常规：保存目录、开机自启、录完释放内存、自动清缓存、复制文件路径到剪贴板、保存后弹通知、自动安装普通更新、检查更新。
- 快捷键：开始/停止和暂停快捷键（可叠加 Ctrl/Alt/Shift/Win）、倒计时、停止键长按确认（默认关，按一下开/关）。
- 录制：帧率、分辨率、编码、码率、鼠标、系统声音、麦克风。
- 取景与提示：全屏 / 选择窗口或区域 / 沿用上次、红框粗细、提示音风格与试听。
- 改保存目录或带着未保存改动关窗口会弹窗确认。

## 已测数据

下表在 1920×1080@240Hz、125% 缩放、16 线程 CPU 上实测，1080p60 H.264 Q80。成片大小随画面内容变化，不写死数值。

| 指标 | 数值 |
| --- | --- |
| 录制时工作集峰值 | 约 40 MB（v0.4.5 实测 39.69 MB） |
| 整机 CPU | 1.3% |
| 成片大小 | 随内容变化（默认智能画质 Q80 VBR） |
| 停录后回收 | 工作集和缓存自动释放（v0.5.3 日志实测 78 MB → 0.8 MB） |

“停录后”指录制线程和编码器释放并执行裁剪后的私有内存，不等于整个进程占用。

## 构建与测试

```
cargo test --workspace
cargo build --release
```

需要 Rust 工具链和 Windows SDK（`rc.exe`，用于图标和版本信息）。

## 代码签名政策（Code signing policy）

Free code signing provided by SignPath.io, certificate by SignPath Foundation.

- 提交者与审核者：SYSYQY（@sysyqy，仓库所有者、唯一维护者）
- 批准者：SYSYQY（@sysyqy）
- 隐私说明：[web/privacy.html](web/privacy.html) 与 [PRIVACY.md](PRIVACY.md)
- 完整政策：https://sysyqy.github.io/recframe/code-signing.html

## 协议

GPL-3.0-only，见 `LICENSE` 和 `NOTICE`。“RECFrame”“RECFrame QY”和图标归 SYSYQY，商标说明见 `NOTICE`。
