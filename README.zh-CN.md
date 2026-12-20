# RECFrame

轻量的 Windows 录屏软件，用 Rust 写成：按一下热键开始，再按一下结束，录哪块都有红框提示，结束直接出 MP4。免安装单文件 exe，不要账号，没有广告，内存占用低，录完可以把视频文件本身复制到剪贴板。

[官网](https://sysyqy.github.io/recframe/) · [下载页](https://github.com/sysyqy/recframe/releases) · [English](README.md)

## 能做什么

- 按 `PrtSc` 开始录，再按一次结束；`Pause` 暂停、继续。
- 录制区域四边画红框，一眼看出正在录哪块。红框默认不进入成片。
- 默认录光标所在显示器；也可以列出窗口选一个，或拖框选区域。
- 保存为 `RECFrame QY_年月日_时分秒.mp4`，录完可把视频文件本身复制到剪贴板并弹 Windows 通知（都能关）。
- 每次运行写日志：`%LOCALAPPDATA%\RECFrame\logs\RECFrame QY_YYYY-MM-DD.log`。

## 安装与更新

到下载页取 `RECFrame-vX.Y.Z-windows-x64.zip`（或单文件 `.exe`），解压运行 `RECFrame.exe`。需要 Windows 10 2004 及以上，x64。

RECFrame 启动时和之后每 6 小时读取 GitHub 最新发行版里的 `update.json`。普通更新提示一次，可在设置里关掉自动安装。清单里标了 `force` 的紧急更新会问“立即更新 / 稍后 / 退出”，不更新时录制不可用，热键也不响应。仅本地验收可用 `RECFRAME_UPDATE_URL` 覆盖清单地址；未设置时生产路径仍读取 GitHub release。

平台：目前只发布 Windows。macOS 和 Linux 在计划里，还没做出来。

## 设置项

设置窗口是分组卡片的详情页样式，四个分页：常规、快捷键与计时、画面、声音与取景。

- 常规：保存目录、开机自动启动、自动安装普通更新、检查更新、录制后自动释放闲置内存、录制后自动清理临时缓存 / 清理缓存、录完把视频复制到剪贴板、保存后弹出 Windows 通知。
- 快捷键与计时：全局快捷键（开始 / 结束、暂停 / 继续，可叠加 Ctrl/Alt/Shift/Win）、开始前倒计时、停止键长按确认（按一下、0.5 秒、1.0 秒、1.5 秒四档）。
- 画面：录制目标（全屏 / 选择窗口或区域 / 沿用上次，带实时缩略预览）、帧率、分辨率、自定义上限、视频编码、录制鼠标光标、视频码率。
- 声音与取景：提示音风格、录制系统声音、录制麦克风、麦克风设备、显示取景红框与时间码、播放录制提示音、取景红框粗细（细 2 / 标准 3.5 / 粗 6 像素，预览随档位联动）。提示音在“声音与取景”页，不在“画面”页。
- 多选一的设置统一用下拉框。提示音风格有柔和（默认）、双音、玻璃、木琴、极简、气泡、系统提示音七种，在下拉里选中就会试听。改动先写入草稿，点侧栏“保存”后生效；“保存”按钮只在有改动时出现。改保存目录或带着未保存改动关窗口会弹窗确认；不提供导入配置。

## 已测数据

下表来自 v0.5.9 Release 构建，在 Windows 11 x64、Ryzen 9 5900HX + RTX 3060 Laptop、1920×1080@240Hz、125% 缩放上实测。录制目标为显示器 1，1080p60、H.264 智能画质。成片大小随画面内容变化，不写死数值。

| 指标 | 数值 |
| --- | --- |
| 本地第四轮 c Release 体积 | 436,224 字节；官网已发布资产仍是旧 0.5.9 构建 |
| 启动空闲 | 工作集 31,391,744 字节，私有 10,563,584 字节 |
| 打开设置窗口 | 工作集 31,391,744 字节，私有 10,563,584 字节 |
| 录制峰值（配置为 1080p60） | 工作集 98,144,256 字节，私有 72,511,488 字节；未用外部解码器复核成片分辨率/帧率 |
| 停录并封装完成后 | 工作集 56,676,352 字节，私有 15,368,192 字节 |

“停录后”指停录 30 秒后的采样；本次验收把 trim_memory=false，没有主动裁剪工作集。私有内存是否立即归还由系统决定。以上是同一台机器的单次实测，数据会有小幅波动。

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

Apache-2.0，见 `LICENSE` 和 `NOTICE`。“RECFrame”和图标是 SYSYQY 的商标，说明见 `NOTICE`。随包字体子集使用 SIL Open Font License 1.1（见 `assets/fonts/`）。
