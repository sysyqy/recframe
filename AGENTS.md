# AGENTS.md

给在这个仓库里干活的 AI 代理看的约定。

## 先读规格

动手前先读 `PROJECT_SPEC_V0.1.md`。规格和代码冲突时，先问维护者，不要自己改规格。

## 如实写

- 软件已经发布 V0.1.0。README、发行说明和网站只写已经实现或实测过的内容。
- 没有实测的性能、占用、启动时间、安装包体积，一个数字都不写；写出来的数字要带机器、设置和测量方法。
- 不伪造预览图、测试结果或用户反馈。

## 目录

规格第 6 节给了建议结构。只建当前用得到的目录，不提前加其他平台的空壳。`assets/` 与 `build.rs` 负责图标与 Windows 清单资源；`web/` 是项目页源码，由 `.github/workflows/deploy.yml` 发布；`.github/workflows/ci.yml` 在 Windows 上跑测试和发布构建；`.github/workflows/release-windows.yml` 在推送 `v*` 标签时打包并发布发行版。

## 提交

- 按文件名 `git add`，不用 `git add -A` 或 `git add .`。
- 提交标题写清具体改动，用 `feat:`、`fix:`、`chore:` 开头，不用营销词。
- 截图、缓存、临时文件等过程产物不进仓库（验收报告、资源基线明细放在仓库外的非公开工作区）。
- 不提交密钥、令牌、个人路径和账号信息。

## 平台

Windows 10 2004 及以上、x64 是当前发布目标。macOS 和 Linux 只做规划，没有实现前不在文档里写成已支持。

## 验收

- `cargo test --workspace`：设置读写、文件命名、日志轮转、SHA-256、更新清单解析等单元测试。
- `cargo run --release -- --record <秒>`：按设置文件录制鼠标所在显示器并打印实际参数。
- 诊断日志：`%LOCALAPPDATA%\RECFrame\logs\RECFrame QY_diag_YYYY-MM-DD.log`，录制期间每 2 秒采样一次。
- 仅验收用的环境变量 `RECFRAME_MIN_FREE_BYTES` 可以临时调高磁盘余量阈值，用来触发「磁盘不足提前收尾」路径；不要写进用户文档。

## 授权

GPL-3.0-only（见 `LICENSE`）。版权与商标说明见 `NOTICE`，第三方修改版不得使用 RECFrame 名称与图标。不复制 WCap 的代码或资源。

