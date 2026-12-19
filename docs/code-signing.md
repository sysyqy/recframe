# 免费代码签名（SignPath Foundation）申请说明

状态：材料已备好，等 SYSYQY 本人登录 SignPath 提交。外部网站注册要用本人 GitHub 或邮箱登录并勾选协议，别人代点有安全风险，这一步只能自己来。

## 申请前确认

- 仓库公开：https://github.com/sysyqy/recframe
- 协议：GPL-3.0-only（OSI 认可的开源协议）
- 项目类型：Windows 桌面录屏工具，无广告、无捆绑、无遥测，免费无付费版
- 已有公开的 GitHub Actions 构建：`.github/workflows/release-windows.yml`

## 申请步骤

1. 打开 https://signpath.org/foundation/ ，点申请入口，用 GitHub 账号登录。
2. 填写项目信息：
   - Project name: RECFrame QY
   - Repository: https://github.com/sysyqy/recframe
   - License: GPL-3.0-only
   - Website: https://sysyqy.github.io/recframe/
   - Download page: https://github.com/sysyqy/recframe/releases
   - Maintainer: SYSYQY
3. 项目说明参考（可直接粘贴）：

   > RECFrame QY is a lightweight, open-source screen recorder for Windows written in Rust. It is a single portable executable with no installer, no telemetry, no account, and no paid tier. The source code is licensed under GPL-3.0-only and is built reproducibly in public GitHub Actions. We request free code signing for our release binaries so Windows SmartScreen does not warn users about an unknown publisher.

4. 提交后等邮件；通过后安装 SignPath GitHub App 到 `sysyqy/recframe` 仓库。
5. 在 SignPath 后台创建 artifact configuration（选择 `RECFrame.exe`）和 signing policy（仅 tag `v*` 触发）。
6. 把后台给的 organization id、project slug、policy slug、artifact config id 填进 GitHub 仓库的 Variables，把 API token 放进 Secrets，再在 `release-windows.yml` 的构建步骤后、打包 zip 前调用 `signpath/github-action-submit-signing-request`。

## 注意

- 免费签名使用 SignPath Foundation 的证书，SmartScreen 信誉会随签名版本的下载量逐步积累；刚换上签名版本时仍可能提示，只是发布者会显示正确名称。
- 通过之前，发布页继续提供 `SHA256SUMS.txt` 供用户自行校验。
- 不要把 SignPath API token 写进仓库，只放 GitHub Secrets。