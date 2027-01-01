# RECFrame v0.6.6

## 本次更新

- **修复录屏红框被任务栏与截图遮罩遮挡**：将 Z 序检测改为自顶向下完整扫描所有红边与时间码窗口（此前仅从上边向上扫，漏掉压在底边之上的任务栏），并补充 `WS_EX_TOPMOST` 状态检查。
- **过滤隐藏/更高频带窗口并增强抬升策略**：忽略 DWM `cloaked` 窗口与无法超越的更高系统频带（如开始菜单、锁屏）；移除会抑制重排的 `SWP_NOSENDCHANGING` / `SWP_NOREDRAW`，必要时执行 `NOTOPMOST → TOPMOST` 重排压回任务栏与全屏截图遮罩（如 Manggo）上方。
- **前景切换事件驱动即时置顶**：挂载 `EVENT_SYSTEM_FOREGROUND` WinEvent 钩子（仅录制期间启用），并配合 `150 ms` 兜底检查与首次显示立即抬升。
- **修复区域框选被任务栏挡住底边**：区域框选窗口改为无 owner 独立顶层并显式置顶，可直接框选到任务栏区域。

## 下载

- 可执行文件：`RECFrame-v0.6.6.exe`
- 便携版：`RECFrame-v0.6.6-windows-x64.zip`
- 校验：`SHA256SUMS.txt`
- 系统要求：Windows 10 2004 及以上 / Windows 11，x64
- 保持 Apache-2.0 开源。
