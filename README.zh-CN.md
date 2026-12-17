# RecFrame

按一下快捷键录制屏幕，MP4 自动保存到你选的文件夹。

> 状态：V0.1 开发中。Windows 录制核心已经能跑：托盘热键、屏幕采集、系统声音和 MP4 输出。暂停与继续、设置界面、倒计时、录制边框和录制目标选择还没做，也没有安装包或发行版。

- 平台：Windows 10 2004 及以上，x64
- 授权：GPL-3.0（公开时附 LICENSE）
- 规格：[PROJECT_SPEC_V0.1.md](PROJECT_SPEC_V0.1.md)
- 项目页源码：[`web/`](web/)，仓库公开并开启 Pages 后由 `.github/workflows/deploy.yml` 发布

## 计划中的操作

| 操作 | 按键 |
| --- | --- |
| 开始 / 结束录制 | PrtSc |
| 暂停 / 继续 | Shift + PrtSc |

快捷键可以在设置里改。被系统或其他软件占用时，程序会明确显示未注册。

## 计划中的默认值

- 登录后自动启动托盘程序，只监听快捷键，不自动录制
- 录鼠标所在的显示器
- 60 FPS
- 录系统声音，不录麦克风
- 不倒计时
- 录制边框和控制条不写进视频
- 成片存到 `C:\Recording`，文件名 `record_YYYYMMDD_HHMMSS.mp4`

## 开发版

需要 Windows 10 2004 及以上（x64）和 Rust 工具链。

```text
cargo run --release -- --record 6
```

录制鼠标所在显示器 6 秒，成片存到 `C:\Recording` 后退出。不带参数运行会常驻托盘，按 `PrtSc` 开始或结束录制。

## 还没验证的事

帧率、占用、启动时间、安装包体积都要等实测。实测前 README、发行说明和网站文章里不写这些数字。

## 名字

RecFrame 是暂用名。GitHub 上已有同名的公开项目 [fillin-inc/RecFrame](https://github.com/fillin-inc/RecFrame)，公开前要再查一次。

## 仓库里有什么

- `PROJECT_SPEC_V0.1.md`：V0.1 设计规格
- `AGENTS.md`：给 AI 协作者的约定
- `README.md` / `README.zh-CN.md`：本文件
- `Cargo.toml`、`src/`、`crates/`：V0.1 的 Windows 实现（Rust）
- `web/`：项目页源码
