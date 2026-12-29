# RECFrame v0.6.3

## 本次更新

- **单时钟真 CFR 节拍**：重构采集端为单生产者高精等待定时器（`CreateWaitableTimerExW`）+ WGC 三缓冲最新帧暂存，使用精确有理数时间轴与 60 Hz 边界 2 ms 相位宽容，消除 50–60 FPS 成片间隔抖动与「卡卡的」观感；编码器开启低延迟提示并按精确帧时长写入（实测 1080p60 连续录屏 `avg_frame_rate=60/1`、`VFR=0.000000`）。
- **切窗红框零闪烁**：4 条录制边框改用 `UpdateLayeredWindow` 持久 DWM 合成表面，覆盖层线程切换为 `MsgWaitForMultipleObjectsEx` 即时消息泵，并仅在外部可见置顶窗口真正遮挡时用 `DeferWindowPos` 原子抬升，避免切窗或开关界面时闪烁。
- **弹窗不内缩、无残留态**：移除设置页子弹窗（「检查更新」「清理缓存」等）的底图缩小动画与卡片逐帧缩放，保持底层 1:1 比例与柔和压暗遮罩；子弹窗增加 `WS_CLIPSIBLINGS`，关闭后立即清理父窗悬停/按下态并重绘。

## 下载

- 可执行文件：`RECFrame-v0.6.3.exe`
- 便携版：`RECFrame-v0.6.3-windows-x64.zip`
- 校验：`SHA256SUMS.txt`
- 系统要求：Windows 10 2004 及以上 / Windows 11，x64
- 保持 Apache-2.0 开源。
