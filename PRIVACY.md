# RecFrame QY 隐私说明

更新日期：2026-12-19

## 软件本身

RecFrame QY 不收集、不上传任何个人数据，没有账号系统，没有遥测和统计。

- 录制的视频只写入你自己选择的保存目录，文件名形如 `RecFrame QY_20261219_213045.mp4`。
- 设置文件保存在本机 `%APPDATA%\RecFrame\settings.ini`。
- 运行日志保存在本机 `%LOCALAPPDATA%\RecFrame\logs\RecFrame QY_YYYY-MM-DD.log`，超过 4 MB 自动轮转，最多保留 4 个轮转文件。
- 联网只用于检查更新：启动时及之后每 6 小时访问 `https://github.com/sysyqy/recframe/releases/latest/download/update.json`。请求不携带任何本机数据；只有你确认安装更新时才下载新版本程序，并用清单里的 SHA-256 校验。
- 更新失败、检查失败只写本机日志，不影响录制。

## 官网（sysyqy.github.io/recframe）

- 不加载外部字体、统计脚本、广告脚本，不写 Cookie。
- 页面会请求 GitHub API（`api.github.com`）读取最新版本号和下载次数，GitHub 会收到你的 IP 和浏览器信息；这是页面唯一的外部请求。
- 主题选择（自动/浅色/深色）保存在浏览器 localStorage，不上传。
- 白天/夜景壁纸用设备本地时区估算当地日落时间，在本地切换，位置信息不离开设备。

## 联系

问题与反馈请到 https://github.com/sysyqy/recframe/issues 提交。
