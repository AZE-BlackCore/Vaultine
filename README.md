[English](README.en.md) | 简体中文

<div align="center">
  <h1>Vaultine</h1>
  <p><strong>密码只存在你机器上的一个加密文件里——不注册账号、不上传云端。</strong></p>
  <p>
    <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-0.8.1-2563eb?style=flat-square" alt="Version 0.8.1" /></a>
    <a href="https://github.com/AZE-BlackCore/Vaultine/actions/workflows/ci.yml"><img src="https://github.com/AZE-BlackCore/Vaultine/actions/workflows/ci.yml/badge.svg?branch=dev" alt="CI (dev)" /></a>
    <a href="https://github.com/AZE-BlackCore/Vaultine/actions/workflows/release.yml"><img src="https://github.com/AZE-BlackCore/Vaultine/actions/workflows/release.yml/badge.svg" alt="Release" /></a>
    <img src="https://img.shields.io/badge/license-MIT-2563eb?style=flat-square" alt="License: MIT" />
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078d4?style=flat-square" alt="Windows 10/11 x64" />
    <img src="https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square" alt="Tauri 2" />
    <img src="https://img.shields.io/badge/Rust-1-000000?style=flat-square" alt="Rust" />
  </p>
  <p>
    <a href="https://gitcode.com/AZE-BlackCore/Vaultine/releases/tag/v0.8.1">下载 0.8.1</a> ·
    <a href="https://gitcode.com/AZE-BlackCore/Vaultine">GitCode 仓库</a> ·
    <a href="https://github.com/AZE-BlackCore/Vaultine">GitHub 仓库</a> ·
    <a href="CHANGELOG.md">更新日志</a> ·
    <a href="docs/01-%E6%9E%B6%E6%9E%84%E8%AE%BE%E8%AE%A1.md">架构设计</a> ·
    <a href="docs/04-%E5%AE%89%E5%85%A8%E5%AE%A1%E8%AE%A1.md">安全审计</a>
  </p>
</div>

---

Vaultine 是一款本地优先的密码管理器：保险库保存在本机**一个加密文件** `personal.vault` 里，解开它只需要你自己设置的主密码；浏览器的「记住密码」和它比，还多了改密历史、安全体检、TOTP、历史版本与 WebDAV / Git 仓库同步。浏览器插件可以帮你填表、存新账号、生成强密码，但插件自己不存任何凭据，每次都要向桌面端现问。

## 目录

- [特性](#特性)
- [界面预览](#界面预览)
- [快速开始](#快速开始)
- [使用指南](#使用指南)
- [安全与隐私](#安全与隐私)
- [已知限制](#已知限制)
- [文档](#文档)
- [参与贡献](#参与贡献)
- [许可证](#许可证)

## 特性

- **条目管理**：标题、账号、密码、网址、备注、标签、收藏；改密时自动记录最多 5 条历史口令。
- **密码生成器**：随机密码（长度与字符集可选）与口令短语（4–12 个常见英文词），随机数来自系统加密随机源，插件复用同一实现。
- **全局唤出与托盘常驻**：默认 `Ctrl+Alt+V` 唤起窗口并聚焦搜索框；关闭收进托盘，可一键锁定。
- **密码安全体检**：逐条计算强度与熵，标记弱口令 / 常见口令 / 重复使用 / 近似复用 / 一年未改 / 明文 HTTP；可一键比对 Have I Been Pwned（只发 SHA-1 前 5 位）。
- **两步验证码**：内置 TOTP，每 30 秒刷新，不依赖外部库。
- **历史版本**：每次保存前整份留档（最多 5 份），可先预览某一版的条目标题与账号再决定回滚。
- **导入 / 导出**：导出 CSV / JSON（默认不含密码）；导入自动识别 Bitwarden（JSON / CSV）、本程序导出 JSON 与通用 CSV。
- **浏览器填充**：Chrome / Edge / Chromium 与 Firefox；仅当「用户点击 + 域名匹配 + 保险库已解锁」时才从桌面端取回凭据；支持按站点开启自动填充。
- **WebDAV 同步**：上传的始终是加密文件本体；支持按条目三方自动合并、冲突副本、删除墓碑与定时自动同步。
- **Git 仓库同步（GitCode / GitHub）**：把加密的 `.vault` 作为一个文件提交到 HTTPS Git 仓库（GitCode 或 GitHub 私有仓库），提交历史即版本历史，可在界面里查看并恢复任意一版；手动同步时还会在仓库根目录自动维护脱敏后的 `README.md` 与 `CHANGELOG.md`（更新记录）；只用手动同步，只上传密文。
- **Windows Hello 快速解锁**：主密码辅助登录方式（不能用于创建保险库）。
- **主题**：深色 / 护眼一键切换，偏好保存在本机。
- **界面语言**：桌面端与浏览器插件均支持简体中文 / English；桌面端在「设置 → 界面与语言」切换并记住选择（未设置时跟随系统语言），插件跟随浏览器界面语言；扩展的名称与描述通过 `_locales` 同步本地化。

## 界面预览

> 以下截图摄于 0.5.0：0.5.1 在顶栏新增主题切换按钮、侧栏新增「关于」入口；0.6.0 在「同步」页新增「Git 仓库」页签（0.8.0 起支持 GitCode / GitHub 两种仓库）。整体布局未变；0.8.0 新增界面语言切换并补齐英文界面与英文文档；0.8.1 设置页改为左侧分组导航、密码健康页改为三栏布局。同步页、设置页与密码健康页以程序内实际界面为准。

| 桌面端主界面 | 窄屏布局 |
|---|---|
| ![桌面端主界面与新建条目面板](docs/screenshots/window-newentry-desktop.webp) | ![窄屏详情面板](docs/screenshots/window-newentry-mobile.webp) |
| **浏览器插件** | **WebDAV 同步** |
| ![扩展弹窗](docs/screenshots/extension-popup-main.webp) | ![WebDAV 同步面板](docs/screenshots/sync-webdav.webp) |
| **安全设置 · 历史版本** | **Windows Hello 解锁** |
| ![历史版本](docs/screenshots/settings-history.webp) | ![Windows Hello 解锁](docs/screenshots/hello-lockscreen.webp) |

## 快速开始

### 系统要求

- Windows 10 / 11 x64（界面基于 WebView2，Win11 自带，Win10 通常随 Edge 已安装）
- 桌面端与浏览器插件**同号发行**

### 安装

从 [GitCode Release v0.8.1](https://gitcode.com/AZE-BlackCore/Vaultine/releases/tag/v0.8.1) 下载当前版本 0.8.1 对应资产：

| 文件 | 用途 |
|---|---|
| `Vaultine-Desktop-0.8.1-win-x64-setup.exe` | 安装版，装到 `%LOCALAPPDATA%\Vaultine`，不需要管理员权限 |
| `Vaultine-Desktop-0.8.1-win-x64-portable.zip` | 绿色版，解压即用，两个 exe 必须放在同一目录 |
| `Vaultine-Extension-0.8.1.zip` | 浏览器插件（Chrome / Edge / Chromium）· **扩展商店提交包**：仅含运行所需文件，用于上传 Edge Add-ons / Chrome Web Store |
| `Vaultine-Extension-0.8.1-unpacked.zip` | 同一插件的解压加载版：附 native host 注册脚本与安装说明，本地加载或未上架商店时使用 |
| `Vaultine-Extension-Firefox-0.8.1.zip` | 同一插件的 Firefox 版（Manifest V2，解压 / 临时载入） |
| `SHA256SUMS.txt` | 本次发行全部资产的 SHA-256 清单 |

```powershell
Get-FileHash .\Vaultine-Desktop-0.8.1-win-x64-setup.exe -Algorithm SHA256   # 核对哈希
```

> 安装包与 exe 未做数字签名，SmartScreen 可能提示「未知发布者」，请核对哈希后再放行。

### 数据位置

- 保险库本体：`%APPDATA%\io.vaultine.desktop\vaults\personal.vault`（自包含，头部带 KDF 参数与 salt；**备份就是复制这一个文件**）。
- 历史版本：`%APPDATA%\io.vaultine.desktop\history\`（最近 5 份）。
- 同步配置（`sync\`，含 WebDAV 配置与 Git 仓库配置 / 加密令牌）与 Hello 材料（`hello.secret`）绑定当前 Windows 账户，不必备份；Git 同步在 `git\repo\` 下维护一份本地镜像仓库（只含密文与提交记录），断开 Git 同步时一并清除；卸载或删除程序不会自动清除上述文件。

## 使用指南

### 1. 首次设置与日常使用

启动 Vaultine 设置主密码（**不落盘、不上传、无法找回**）；点「新建条目」填写标题、账号、密码、网址后保存。复制密码后剪贴板 60 秒自动清空；空闲 10 分钟自动锁定。

### 2. 安装浏览器插件

1. 从扩展商店（Edge Add-ons / Chrome Web Store）安装时：安装后打开 `edge://extensions`（Chrome 为 `chrome://extensions`）查看扩展卡片上分配的扩展 ID。当前尚未上架，请使用下面的解压加载方式。
2. 解压加载（本地 / 未上架）：将 `Vaultine-Extension-0.8.1-unpacked.zip` 解压到固定目录，在 `edge://extensions`（Chrome 为 `chrome://extensions`）打开开发者模式并「加载已解压的扩展程序」；本地加载的扩展 ID 固定为 `idpikjolgodadenagichknphpbffkkhp`。`Vaultine-Extension-0.8.1.zip` 是只含运行所需文件的商店提交包，用于上传 Edge Add-ons / Chrome Web Store：不含 native host 注册脚本，并在打包时剥离了 manifest 的 `key` 字段（Edge Add-ons 校验不允许 manifest 含 `key`）；本地解压加载请用 `Vaultine-Extension-0.8.1-unpacked.zip`（保留 `key`，本地扩展 ID 固定为 `idpikjolgodadenagichknphpbffkkhp`）。
3. 打开桌面端 **安全设置 → 浏览器插件**，填入扩展 ID 并点「注册到浏览器」，重启浏览器生效。每个浏览器 profile 各登记一次；桌面端最多同时放行 3 个 ID（Chrome、Edge 与商店版并用时按各自卡片上的 ID 填写）。
4. Firefox 版解压后在 `about:debugging#/runtime/this-firefox` 临时载入，并按插件包内 `native-host\install-native-host.ps1` 注册。

### 3. 配置 WebDAV 同步

左侧「同步」填写 WebDAV 目录地址、用户名与应用密码 → 保存并启用 → 立即同步；可开启 15 分钟 / 30 分钟 / 1 小时定时自动同步。`http://` 地址默认被拒，内网自建 DAV 需显式允许明文 HTTP。

### 4. 配置 Git 仓库同步（GitCode / GitHub）

先确认本机已安装 Git for Windows 并加入 `PATH`，再在 GitCode 或 GitHub 建一个私有仓库并创建有仓库读写权限的访问令牌。打开左侧「同步」→ 切到「Git 仓库（GitCode / GitHub）」页签，填写仓库 HTTPS 地址、分支（默认 `main`）、仓库内文件路径（默认 `vault/personal.vault`）与访问令牌 → 测试连接 → 保存并启用 → 立即同步。

- 平台按仓库地址自动识别：`https://github.com/<用户名>/<仓库>.git` 走 GitHub（访问令牌填 Personal Access Token，经典或细粒度均可，需仓库读写权限；git 认证用户名为 `x-access-token`）；`https://gitcode.com/<用户名>/<仓库>.git` 走 GitCode / GitLab 系（访问令牌按 GitCode 访问令牌创建；认证用户名 `oauth2`）。界面右上角徽章会显示当前识别到的平台。
- 「立即同步」会自动判断方向：只有一边变化就上传或下载那一边；两边都改过（或本地首次连接一个已有保险库的仓库）时会停下来让你选择以哪一边为准，不会自动覆盖。
- 每次上传都会在仓库里生成一个提交，并在仓库根目录一并写入（覆盖）`README.md` 与 `CHANGELOG.md`（更新记录）：前者说明仓库内容、当前状态与恢复方法，后者按时间倒序列出每次上传 / 恢复旧版的版本号、大小与动作。两份文件与 `.vault` 在同一个提交里，不会多出版本记录。
- 这两份文档已脱敏：设备标识只显示前 4 位掩码（如 `3f2a****`），只写版本号、UTC 时间、字节数、动作与短提交哈希，不写入本机路径、Windows 用户名、主机名、邮箱、令牌或仓库地址里的凭据；旧提交的原始说明也不会被搬运进文档。
- 点「加载版本历史」可以看到改过 `.vault` 的提交列表，选择「恢复」会把对应版本的内容取回本地，并再生成一个新提交（同时刷新 `README.md` 与更新记录），不改写已有历史。
- 「断开」只清除本机配置、令牌与本地镜像仓库，不会改动远端仓库。

### 5. 安全体检与历史回滚

在安全设置中查看密码体检结果并比对泄露库；在「历史版本」预览并回滚整库备份；在「导入 / 导出」中从 Bitwarden 或其他密码管理器迁移。

## 安全与隐私

- **本地加密**：主密码从不落盘；`Argon2id（64 MiB × 3 轮 × 4 并行）+ 随机 salt` 派生 32 字节文件密钥，文件为「明文头 + ChaCha20-Poly1305 密文」，头部整体作为附加认证数据。
- **内存保护**：解锁后的明文只在本进程内存，锁定时立即清零并由 `zeroize` 擦除；密钥内存页被锁定；系统锁屏 / 切换用户 / 休眠 / 关屏会立刻擦除密钥。
- **写入安全**：落盘采用「写临时文件 → 刷盘 → 原子改名覆盖」；主密码连续错 3 次后指数退避（最长 30 秒）。
- **WebDAV**：上传的是 `.vault` 原始字节，中间不解密；同步凭据用 Windows DPAPI 加密并绑定当前 Windows 账户。
- **Git 仓库同步**：提交进仓库的只是加密后的 `.vault` 原始字节，仓库与提交历史里没有主密码或明文；手动同步时一并写入仓库根目录的 `README.md` 与 `CHANGELOG.md` 已脱敏（设备标识仅保留前 4 位掩码，不含本机路径、用户名、主机名、邮箱或凭据，时间为 UTC），只写版本号、大小、动作与短提交哈希；新提交的提交说明里的设备标识也只写掩码；访问令牌用 Windows DPAPI 加密后单独保存，只在调用 `git` 联网时临时注入请求头，**不写入**本地镜像仓库的 `.git/config`，也不回传界面显示；仓库地址只接受不含用户名与令牌的 `https://` 地址；GitHub 与 GitCode 的令牌按仓库主机名分别以 `x-access-token` / `oauth2` 方式认证。
- **权限边界**：界面进程只有受限 IPC 能力集，文件读写与导出在 Rust 侧完成；导出默认不含密码与 TOTP，含密码时给出明文警告并收紧文件权限。
- **不收集数据**：不需要账号、不联网注册、不上传云端、不收集遥测；仅在你主动触发时访问 Have I Been Pwned、WebDAV 服务或调用本机 `git` 访问你配置的 Git 仓库。
- **边界说明**：挡得住捡到设备的人、同机的其他 Windows 账户与被拖走的云盘副本；**挡不住**已以你的账户运行起来的恶意软件或管理员权限进程直接读取库文件。

## 已知限制

- **仅手动同步**：Git 仓库同步目前只支持手动点「立即同步」，没有定时自动同步；需要本机安装 Git for Windows 并在 `PATH` 中，仓库地址只支持 HTTPS；支持 GitCode 与 GitHub（`github.com` 走 GitHub 认证，其余按 GitCode / GitLab 系 `oauth2` 处理，未针对其他托管平台做验证）。
- **更新记录有上限**：仓库里的 `CHANGELOG.md` 只保留最近 20 条（含本次），更早的版本仍可在 Git 提交历史里找到并恢复；`README.md` 与 `CHANGELOG.md` 每次手动同步会整体覆盖，请勿在仓库里手工改写这两个文件。
- **不做自动合并**：Git 仓库同步按整份密文比较（Git blob 指纹），两边都改过时只能手动选择方向；恢复旧版会以新提交推送，而不是回退分支指向。
- WebDAV 同步由程序内置实现，不依赖外部工具：服务端需支持 `PROPFIND`(depth 0)、`GET`、`PUT`、`MKCOL`；条目级自动合并需要库已解锁、存在上次同步基线且三份均可解密，否则只能手动选方向。
- 0.5.0 起库文件格式为 v2，0.4.x 及更早版本无法打开；0.5.0 可打开并就地升级 v1 库，升级后不可回退。
- **忘记主密码无法恢复**，没有找回入口。
- Windows Hello 默认关闭且只能辅助登录，改主密码后需重新开启。
- 导入支持 Bitwarden（未加密 JSON / CSV）、本程序 JSON 与通用 CSV；KeePass `.kdbx` 与 1Password 1PIF 未实现。
- 历史版本只保留最近 5 份；条目改密历史只保留 5 条。
- 浏览器插件包已按 Edge 扩展商店规范整理（`Vaultine-Extension-0.8.1.zip` 为仅含运行所需文件的商店提交包），但尚未上架商店，当前通过 `Vaultine-Extension-0.8.1-unpacked.zip` 解压加载使用；从商店安装后的扩展 ID 以 `edge://extensions` 显示为准，需要在桌面端重新登记，每个浏览器需各自注册一次，换 Windows 账户、profile 或机器也要重新注册。
- 按站点开启自动填充后，该站点被 XSS 污染时密码进入页面即可能被读取（自动填充本身的代价，默认关闭）。
- 安装包与 exe 未做数字签名；`Program Files` 的 perMachine 安装模式未打包验证。
- 定时同步在程序完全退出期间不运行；墓碑保留 1 年、最多 500 条。
- 窗口圆角使用 Windows 11 DWM 系统圆角，Win10 上为直角。

## 文档

| 文档 | 内容 |
|---|---|
| [`CHANGELOG.md`](CHANGELOG.md) | 版本更新记录 |
| [`PRIVACY.md`](PRIVACY.md) | 浏览器扩展隐私政策（Edge 加载项商店） |
| [`PRIVACY.en.md`](PRIVACY.en.md) | Browser extension privacy policy (English) |
| [`README.en.md`](README.en.md) | English README (project introduction, usage, security and limitations) |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Contributing guide: branch model, checks, PR expectations and release flow |
| [`SECURITY.md`](SECURITY.md) | Security policy: private vulnerability reporting and threat boundary |
| [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) | Contributor Covenant code of conduct |
| [`docs/01-架构设计.md`](docs/01-架构设计.md) | 三层划分、状态机与命令清单 |
| [`docs/02-Vault文件格式规范.md`](docs/02-Vault文件格式规范.md) | 文件头、密文布局与版本演进 |
| [`docs/03-构建与验证记录.md`](docs/03-构建与验证记录.md) | 每轮改动的实测过程 |
| [`docs/04-安全审计.md`](docs/04-安全审计.md) | 威胁模型边界、修复记录与依赖扫描结论 |
| [`docs/05-开发与构建.md`](docs/05-开发与构建.md) | 前置依赖、常用命令、目录约定与打包脚本 |
| [`docs/en/`](docs/en/) | 英文技术文档：架构设计（[ARCHITECTURE](docs/en/ARCHITECTURE.md)）、文件格式（[VAULT_FORMAT](docs/en/VAULT_FORMAT.md)）、开发与构建（[DEVELOPMENT](docs/en/DEVELOPMENT.md)）、安全审计（[SECURITY_AUDIT](docs/en/SECURITY_AUDIT.md)） |
| [`docs/20270101-Vaultine-0.8.0-全量测试与打包验证.md`](docs/20270101-Vaultine-0.8.0-全量测试与打包验证.md) | 0.8.0 全量测试、双语界面验证与资产哈希（最新） |
| [`docs/20270101-Vaultine-0.6.0-全量测试与打包验证.md`](docs/20270101-Vaultine-0.6.0-全量测试与打包验证.md) | 0.6.0 全量测试、安装卸载实测与资产哈希（历史） |
| [`docs/20261211-Vaultine-0.5.0-全量测试与打包验证.md`](docs/20261211-Vaultine-0.5.0-全量测试与打包验证.md) | 0.5.0 全量测试与打包验证（历史） |
| [`docs/20261213-Vaultine-双分支状态与开发路线图.md`](docs/20261213-Vaultine-双分支状态与开发路线图.md) | 分支状态与路线图 |
| [`docs/20270101-Git仓库同步方案.md`](docs/20270101-Git仓库同步方案.md) | Git 仓库同步的设计取舍、命令清单与版本恢复语义 |
| [`docs/20270101-Git同步-GitHub支持与仓库文档.md`](docs/20270101-Git同步-GitHub支持与仓库文档.md) | 0.7.0：GitHub 平台支持、手动同步写入脱敏 `README.md` / `CHANGELOG.md` 的规则与验证 |
| [`docs/20270101-国际化-双语界面与英文文档.md`](docs/20270101-国际化-双语界面与英文文档.md) | 0.8.0：中/英双语界面（桌面端 + 插件）与英文文档体系 |

## 参与贡献

欢迎提交 Issue 和 Pull Request。`dev` 上的每次提交都会在 GitHub Actions 上跑全量测试（[CI](https://github.com/AZE-BlackCore/Vaultine/actions/workflows/ci.yml)），通过后自动合并进 `main`，由 [Release](https://github.com/AZE-BlackCore/Vaultine/actions/workflows/release.yml) 打包并发布到 GitHub 与 GitCode 两个平台，同时自动通知[官网](https://aze-blackcore.github.io/Vaultine-Website/)同步新版本并上线；构建产物也可在对应 workflow run 的 Artifacts 中下载。开发环境与构建命令见 [`docs/05-开发与构建.md`](docs/05-开发与构建.md)；安全相关改动请同步更新 [`docs/04-安全审计.md`](docs/04-安全审计.md) 并补充测试。反馈问题时请附版本号、Windows 版本、复现步骤与相关日志。

## 许可证

本项目采用 [MIT 许可证](LICENSE) 开源。