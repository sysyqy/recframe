# SignPath 免费代码签名申请教程（中文）

状态：材料已准备好，等 SYSYQY 本人填表提交。不要用别人的 GitHub 或邮箱代填，证书会挂在 SignPath Foundation 名下，后面要绑定你自己的账号和仓库权限。

## 一、先打开申请页

申请页：https://signpath.org/apply

SignPath Foundation 首页：https://signpath.org/

现在这个页面是直接填表，不是先登录：先在表单里填邮箱、姓和名，提交后 SignPath 会按这个邮箱建账号、发审核邮件。想先看账号登录入口，可以打开 https://app.signpath.io/ 。

## 二、逐项怎么填

| 表单字段 | 填什么 |
| --- | --- |
| Project Name | RECFrame |
| Repository URL | https://github.com/sysyqy/recframe |
| Homepage URL | https://sysyqy.github.io/recframe/ |
| Download URL | https://github.com/sysyqy/recframe/releases |
| Privacy Policy URL | 不采集用户数据，这一项可不填；但下载页要写明软件不会向外传输数据（审核通过后把代码签名声明也补到下载页） |
| Wikipedia URL | 不填 |
| Tagline | A small, fast, open-source screen recorder for Windows. |
| Category | Graphics |
| Description | RECFrame 是 Rust 写的开源 Windows 录屏工具，无广告、无捆绑、无遥测、无账号系统、没有付费版；开录显示四边红框，按下热键到停止就是 MP4，代码在 GitHub 公开，由 GitHub Actions 公开构建。 |
| Reputation | 填 GitHub 仓库 Insights / 发布页下载量，或你手上能证明有人使用的材料 |
| Maintainer Type | Individual maintainer(s) |
| Build System | GitHub Actions |
| First Name | 你的名字拼音（按邮箱/账号能对得上就行） |
| Last Name | 你的姓拼音 |
| Email | 你能长期收信的邮箱 |
| Company Name | 不填 |
| Primary Discovery Channel | AI / LLM tools |

勾选第一项：已阅读并同意 SignPath Foundation Code of Conduct，知道证书以 SignPath Foundation 名义签发、违反条款会被吊销。

下面“同意接收其他通讯”可以不勾；最后一项“同意存储和处理个人数据”必须勾，否则表单提交不了。

## 三、提交之后

1. 提交完看邮箱，SignPath 审核通常要一到两周；缺材料会发邮件让你补。
2. 通过后按邮件提示激活账号、登录 https://app.signpath.io/ 。
3. 在 GitHub 给 `sysyqy/recframe` 安装 SignPath GitHub App。
4. 在 SignPath 后台创建 artifact configuration（选 `RECFrame.exe`）和 signing policy（只在 tag `v*` 时签）。
5. 把后台给的 organization id、project slug、policy slug、artifact configuration id 填进 GitHub 仓库的 Variables，API token 放进 Secrets。
6. 在 `release-windows.yml` 构建完、打 zip 前加 `signpath/github-action-submit-signing-request`。

## 四、通过前要补的东西

- 下载页和仓库首页要出现 “Code signing policy” 字样，并写明：Free code signing provided by SignPath.io, certificate by SignPath Foundation；维护者角色（Committers and reviewers、Approvers）写你本人；隐私说明写清楚本程序不会在未请求时把数据传到其他联网系统。
- 通过前继续在发布页提供 `SHA256SUMS.txt`。
- SignPath API token 只放 GitHub Secrets，不要写进仓库。
- 证书是 SignPath Foundation 的 OV 证书，刚换签名版本时 SmartScreen 信誉仍要随下载量积累。
