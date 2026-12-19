# RECFrame QY 隐私说明

更新日期：2026-12-19

## 软件本身

RECFrame QY 不收集、不上传任何个人数据，没有账号系统，没有遥测和统计。

- 录制的视频只写入你自己选择的保存目录，文件名形如 `RECFrame QY_20261219_213045.mp4`。
- 设置文件保存在本机 `%LOCALAPPDATA%\RECFrame\settings.ini`。
- 运行日志只记录启动、热键、录制参数、帧统计和报错，不记录画面内容、按键内容或剪贴板历史。
- 运行日志保存在本机 `%LOCALAPPDATA%\RECFrame\logs\RECFrame QY_YYYY-MM-DD.log`，超过 4 MB 自动轮转，最多保留 4 个轮转文件。
- 联网只用于检查更新：启动时及之后每 6 小时访问 `https://github.com/sysyqy/recframe/releases/latest/download/update.json`。请求不携带任何本机数据；只有你确认安装更新时才下载新版本程序，并用清单里的 SHA-256 校验。
- 更新失败、检查失败只写本机日志，不影响录制。

## 官网（sysyqy.github.io/recframe）

- 不加载外部字体、广告脚本，不写 Cookie。
- 页面会请求 GitHub API（`api.github.com`）读取最新版本号，并汇总 GitHub Releases 里安装包（.exe / .zip）的公开下载次数；GitHub 会收到你的 IP 和浏览器信息。下载由浏览器直接向 GitHub Releases 发起。
- 页面加载第三方访问统计脚本 Busuanzi（`busuanzi.ibruce.info`），只用于显示本站访问次数（PV / UV）。该脚本由第三方提供，可能收到你的 IP、浏览器信息和访问的页面地址；本站不把统计结果与任何个人信息关联，也不用它识别你的身份。脚本加载失败时页面只保留占位符，不影响其他功能。
- 主题选择（自动/浅色/深色）保存在浏览器 localStorage，不上传。
- 浅色/深色主题的壁纸随主题切换，选择只存在本地，不采集位置信息。

## 联系

问题与反馈请到 https://github.com/sysyqy/recframe/issues 提交。
