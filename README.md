<div align="center">
  <h1>Vaultine</h1>
  <p><strong>密码只存在你机器上的一个加密文件里——不注册账号、不上传云端。</strong></p>
  <p>
    <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-0.5.1-2563eb?style=flat-square" alt="Version 0.5.1" /></a>
    <img src="https://img.shields.io/badge/license-%E5%BE%85%E7%A1%AE%E8%AE%A4-f59e0b?style=flat-square" alt="License 待确认" />
    <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078d4?style=flat-square" alt="Windows 10/11 x64" />
    <img src="https://img.shields.io/badge/Tauri-2-24c8db?style=flat-square" alt="Tauri 2" />
    <img src="https://img.shields.io/badge/Rust-1-000000?style=flat-square" alt="Rust" />
  </p>
  <p>
    <a href="https://gitcode.com/AZE-BlackCore/Vaultine">GitCode 仓库</a> ·
    <a href="CHANGELOG.md">更新日志</a> ·
    <a href="docs/01-%E6%9E%B6%E6%9E%84%E8%AE%BE%E8%AE%A1.md">架构设计</a> ·
    <a href="docs/04-%E5%AE%89%E5%85%A8%E5%AE%A1%E8%AE%A1.md">安全审计</a>
  </p>
</div>

---

Vaultine 是一款本地优先的密码管理器：保险库保存在本机**一个加密文件** `personal.vault` 里，解开它只需要你自己设置的主密码；浏览器的「记住密码」和它比，还多了改密历史、安全体检、TOTP、历史版本与 WebDAV 同步。浏览器插件可以帮你填表、存新账号、生成强密码，但插件自己不存任何凭据，每次都要向桌面端现问。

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
- **Windows Hello 快速解锁**：主密码辅助登录方式（不能用于创建保险库）。
- **主题**：深色 / 护眼一键切换，偏好保存在本机。

## 界面预览

> 以下截图摄于 0.5.0；0.5.1 仅在顶栏新增主题切换按钮、侧栏新增「关于」入口，整体布局未变。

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
- 桌面端与浏览器插件**同号发行**；从源码构建需要 Node.js、Rust 工具链与 Tauri 2

### 安装

从 [GitCode Release](https://gitcode.com/AZE-BlackCore/Vaultine/releases/tag/v0.5.1) 下载对应资产：

| 文件 | 用途 |
|---|---|
| `Vaultine-Desktop-0.5.1-win-x64-setup.exe` | 安装版，装到 `%LOCALAPPDATA%\Vaultine`，不需要管理员权限 |
| `Vaultine-Desktop-0.5.1-win-x64-portable.zip` | 绿色版，解压即用，两个 exe 必须放在同一目录 |
| `Vaultine-Extension-0.5.1.zip` | 浏览器插件（Chrome / Edge / Chromium） |
| `Vaultine-Extension-Firefox-0.5.1.zip` | 同一插件的 Firefox 版（Manifest V2） |
| `SHA256SUMS.txt` | 本次发行全部资产的 SHA-256 清单 |

```powershell
Get-FileHash .\Vaultine-Desktop-0.5.1-win-x64-setup.exe -Algorithm SHA256   # 核对哈希
```

> 安装包与 exe 未做数字签名，SmartScreen 可能提示「未知发布者」，请核对哈希后再放行。

### 数据位置

- 保险库本体：`%APPDATA%\io.vaultine.desktop\vaults\personal.vault`（自包含，头部带 KDF 参数与 salt；**备份就是复制这一个文件**）。
- 历史版本：`%APPDATA%\io.vaultine.desktop\history\`（最近 5 份）。
- 同步配置（`sync\`）与 Hello 材料（`hello.secret`）绑定当前 Windows 账户，不必备份；卸载或删除程序不会自动清除上述文件。

## 使用指南

### 1. 首次设置与日常使用

启动 Vaultine 设置主密码（**不落盘、不上传、无法找回**）；点「新建条目」填写标题、账号、密码、网址后保存。复制密码后剪贴板 60 秒自动清空；空闲 10 分钟自动锁定。

### 2. 安装浏览器插件

1. 将 `Vaultine-Extension-0.5.1.zip` 解压到固定目录，在 `chrome://extensions`（Edge 为 `edge://extensions`）打开开发者模式并「加载已解压的扩展程序」。
2. 打开桌面端 **安全设置 → 浏览器插件**，填入扩展 ID（固定为 `idpikjolgodadenagichknphpbffkkhp`）并「注册到浏览器」，重启浏览器生效。
3. Firefox 版解压后在 `about:debugging#/runtime/this-firefox` 临时载入，并按插件包内 `native-host\install-native-host.ps1` 注册。

### 3. 配置 WebDAV 同步

左侧「同步」填写 WebDAV 目录地址、用户名与应用密码 → 保存并启用 → 立即同步；可开启 15 分钟 / 30 分钟 / 1 小时定时自动同步。`http://` 地址默认被拒，内网自建 DAV 需显式允许明文 HTTP。

### 4. 安全体检与历史回滚

在安全设置中查看密码体检结果并比对泄露库；在「历史版本」预览并回滚整库备份；在「导入 / 导出」中从 Bitwarden 或其他密码管理器迁移。

## 安全与隐私

- **本地加密**：主密码从不落盘；`Argon2id（64 MiB × 3 轮 × 4 并行）+ 随机 salt` 派生 32 字节文件密钥，文件为「明文头 + ChaCha20-Poly1305 密文」，头部整体作为附加认证数据。
- **内存保护**：解锁后的明文只在本进程内存，锁定时立即清零并由 `zeroize` 擦除；密钥内存页被锁定；系统锁屏 / 切换用户 / 休眠 / 关屏会立刻擦除密钥。
- **写入安全**：落盘采用「写临时文件 → 刷盘 → 原子改名覆盖」；主密码连续错 3 次后指数退避（最长 30 秒）。
- **WebDAV**：上传的是 `.vault` 原始字节，中间不解密；同步凭据用 Windows DPAPI 加密并绑定当前 Windows 账户。
- **权限边界**：界面进程只有受限 IPC 能力集，文件读写与导出在 Rust 侧完成；导出默认不含密码与 TOTP，含密码时给出明文警告并收紧文件权限。
- **不收集数据**：不需要账号、不联网注册、不上传云端、不收集遥测；仅在你主动触发时访问 Have I Been Pwned 或 WebDAV 服务。
- **边界说明**：挡得住捡到设备的人、同机的其他 Windows 账户与被拖走的云盘副本；**挡不住**已以你的账户运行起来的恶意软件或管理员权限进程直接读取库文件。

## 已知限制

- 同步只支持 WebDAV，且服务端需支持 `PROPFIND`(depth 0)、`GET`、`PUT`、`MKCOL`；条目级自动合并需要库已解锁、存在上次同步基线且三份均可解密，否则只能手动选方向。
- 0.5.0 起库文件格式为 v2，0.4.x 及更早版本无法打开；0.5.0 可打开并就地升级 v1 库，升级后不可回退。
- **忘记主密码无法恢复**，没有找回入口。
- Windows Hello 默认关闭且只能辅助登录，改主密码后需重新开启。
- 导入支持 Bitwarden（未加密 JSON / CSV）、本程序 JSON 与通用 CSV；KeePass `.kdbx` 与 1Password 1PIF 未实现。
- 历史版本只保留最近 5 份；条目改密历史只保留 5 条。
- 浏览器插件以「加载已解压的扩展程序」为主，无商店包；每个浏览器需各自注册一次，换 Windows 账户、profile 或机器也要重新注册。
- 按站点开启自动填充后，该站点被 XSS 污染时密码进入页面即可能被读取（自动填充本身的代价，默认关闭）。
- 安装包与 exe 未做数字签名；`Program Files` 的 perMachine 安装模式未打包验证。
- 定时同步在程序完全退出期间不运行；墓碑保留 1 年、最多 500 条。
- 窗口圆角使用 Windows 11 DWM 系统圆角，Win10 上为直角。

## 文档

| 文档 | 内容 |
|---|---|
| [`CHANGELOG.md`](CHANGELOG.md) | 版本更新记录 |
| [`docs/01-架构设计.md`](docs/01-架构设计.md) | 三层划分、状态机与命令清单 |
| [`docs/02-Vault文件格式规范.md`](docs/02-Vault文件格式规范.md) | 文件头、密文布局与版本演进 |
| [`docs/03-构建与验证记录.md`](docs/03-构建与验证记录.md) | 每轮改动的实测过程 |
| [`docs/04-安全审计.md`](docs/04-安全审计.md) | 威胁模型边界、修复记录与依赖扫描结论 |
| [`docs/05-开发与构建.md`](docs/05-开发与构建.md) | 前置依赖、常用命令、目录约定与打包脚本 |
| [`docs/20261211-Vaultine-0.5.0-全量测试与打包验证.md`](docs/20261211-Vaultine-0.5.0-全量测试与打包验证.md) | 全量测试、安装卸载实测与资产哈希 |
| [`docs/20261213-Vaultine-双分支状态与开发路线图.md`](docs/20261213-Vaultine-双分支状态与开发路线图.md) | 分支状态与路线图 |

## 参与贡献

欢迎提交 Issue 和 Pull Request。

1. 从最新 `dev` 分支创建特性分支，一个分支只做一件事。
2. 提交信息遵循 Conventional Commits；提交前运行 `preflight.ps1` 门禁（版本一致、类型检查、构建与测试）。
3. 安全相关改动请同步更新 `docs/04-安全审计.md` 并补充测试。
4. 反馈问题时请附版本号、Windows 版本、复现步骤与相关日志。

## 许可证

许可证待确认（仓库尚未包含 `LICENSE` 文件）。