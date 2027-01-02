# 变更记录

本文件从 **0.3.0** 开始记录正式发布。更早的逐轮改动过程见
[构建与验证记录](docs/03-构建与验证记录.md)，那里按轮次记了每次改动的原因与实测数据。

版本号规则：桌面端与浏览器插件**同号发行**，`preflight.ps1` 与 `pack.ps1` 会强制两边一致。

---

## [Unreleased]

## v0.8.1 · 布局优化与 Microsoft Store 出包 · 2027-01-02

`PATCH`：界面布局优化（设置页与「关于」去重、密码健康三栏布局）、Microsoft Store EXE/MSI 出包配置与发布流水线修复；不改变保险库格式、加密参数、同步语义与本地 API。

### 新增

- **Microsoft Store 出包**：新增 `src-tauri/tauri.microsoftstore.conf.json`（离线 WebView2 + 静默安装）、`scripts/build-store.ps1` 与 `scripts/sign-windows.ps1`；发布流水线在配置了 `WINDOWS_CERTIFICATE` / `WINDOWS_CERTIFICATE_PASSWORD` 秘密时构建并签名 `Vaultine-Desktop-<ver>-win-x64-store-setup.exe`，随 Release 资产发布，供 Microsoft Store EXE/MSI 提交；未配置证书时跳过构建并清除未签名商店包，不随 Release 发布。

### 变更

- **界面布局优化**：设置页移除与「关于」页重复的版本、运行形态、保险库路径与定位文案，改为左侧分组导航 + 右侧卡片布局，并在「界面与语言」卡片中提供「打开关于」入口；密码健康页改为三栏布局——左栏为健康评分与风险概览，中栏为逐条检测列表，右栏为「泄露比对」与「检测口径」侧栏，窄屏自动折叠为单栏 / 双栏。
- **未签名商店安装包不再构建或发布**：未配置 `WINDOWS_CERTIFICATE` 时，发布流水线跳过 `build-store.ps1` 并清理 `release/*-store-setup.exe`，资产校验强制确认不存在未签名商店包；仅当签名证书已配置并完成签名后才构建、校验并随 Release 发布。
- **发布后自动同步官网**：`.github/workflows/release.yml` 新增 `notify-website` 作业，GitHub Release 发布后通过 `repository_dispatch`（事件类型 `vaultine-release`，携带本次 tag）通知 `Vaultine-Website` 仓库的 `Sync Vaultine release` 工作流立即同步下载页并触发 GitHub Pages 重新部署；需要 Vaultine 仓库 Actions secret `WEBSITE_DISPATCH_TOKEN`（对 `Vaultine-Website` 有 `Contents: write` 权限的令牌），未配置时该作业只给出警告、不影响 GitHub Release 与 GitCode 同步。

### 验证

- 本地 `npm run build`（`tsc --noEmit && vite build`）通过；`dev` 推送后由 GitHub Actions `CI` 跑全量测试，通过后 `Release` 流水线自动合并 `main`、在干净环境复跑全量 `preflight.ps1`、NSIS 构建、资产校验并发布。

## v0.8.0 · 中/英双语界面与国际化文档 · 2027-01-01

`MINOR`：桌面端与浏览器插件支持简体中文 / English 双语界面；补齐英文 README、隐私政策、贡献指南、安全策略、行为准则与 GitHub Issue / PR 模板。不改保险库格式、加密参数、同步语义与本地 API。

### 新增

- **桌面端双语界面**：新增 `src/i18n/` 运行时（`t()` 字典 + `useLang()` 订阅 + `localeTag()`），默认跟随系统语言（`navigator.language`），用户选择保存在 `localStorage`（`vaultine.lang`）；设置页新增「界面语言」分段切换（简体中文 / English），切换即时生效并同步 `<html lang>` 与窗口标题；日期、时间与标签排序使用当前语言区域；英文词典 `src/i18n/en.core.ts` 覆盖全部界面文案。
- **浏览器插件双语界面**：新增 `extension/i18n.js`（74 条英文文案），弹窗与桥接脚本的用户可见文案全部改为 `t()`；语言跟随浏览器界面语言（`chrome.i18n.getUILanguage()`）。清单名称、描述与按钮标题改用 `_locales/en` 与 `_locales/zh_CN` 本地化消息，`default_locale` 为 `en`。
- **英文项目文档**：新增 `README.en.md`（与中文 README 同结构，顶部双向互链）、`PRIVACY.en.md`、`CONTRIBUTING.md`、`SECURITY.md`、`CODE_OF_CONDUCT.md`，以及英文的 `.github/ISSUE_TEMPLATE/bug_report.yml`、`feature_request.yml`、`config.yml` 与 `PULL_REQUEST_TEMPLATE.md`。
- **打包与校验**：`scripts/pack.ps1` 将 `i18n.js` 与 `_locales/**/messages.json` 纳入扩展商店包白名单，按默认语言解析 manifest 的 `__MSG_xxx__` 占位后再校验名称 / 描述长度，并核对 Firefox 清单的本地化键。
- **后端错误消息英文化**：新增 `src/i18n/errors.ts`，在 `src/api.ts` 的 API 边界把 Rust 返回的错误、同步状态 / 结果说明、安全体检原因、热键与 Windows Hello 提示按「静态精确 + 动态正则」规则翻译为英文（未命中规则原样返回）；插件侧新增 `extension/i18n.js` 的 `translateBackend()` 翻译桥接返回的错误。
- **英文技术文档**：新增 `docs/en/ARCHITECTURE.md`、`VAULT_FORMAT.md`、`DEVELOPMENT.md`、`SECURITY_AUDIT.md`，覆盖架构、文件格式、开发构建与安全审计；中英文 README 文档表同步互链。
- **设置改为侧边栏页面**：原「安全设置」弹窗重构为侧边栏菜单的「设置」页面（`SettingsView`），顶栏齿轮按钮改为跳转该页；更换主密码 / 回滚历史版本不再关闭页面，主密码表单在成功后自动清空。

### 变更

- **版本号统一升到 0.8.0**：`package.json` / `package-lock.json` / `tauri.conf.json` / `src-tauri/Cargo.toml` / workspace `Cargo.toml` / `Cargo.lock` / `extension/manifest.json` / `extension/manifest.firefox.json` 全部对齐，桌面端与插件继续同号发行。

### 测试

- 前端 `tsc --noEmit` 与 `vite build` 通过；扩展 `i18n.js` 与全部使用键 100% 覆盖（74/74）。
- `scripts/preflight.ps1 -SkipAudit` 通过（版本一致性、前端类型检查与构建、Rust 测试 160 项全过、release 编译零告警）；扩展打包脚本验证了三类包（商店包剥离 `key` 且含 `i18n.js` 与 `_locales`）。详见 `docs/20270101-Vaultine-0.8.0-全量测试与打包验证.md`。

## v0.7.0 · Git 同步支持 GitHub 与仓库文档 · 2027-01-01

`MINOR`：Git 仓库同步新增 GitHub 平台支持；手动同步（上传 / 恢复旧版）时在仓库根目录一并生成脱敏后的 `README.md` 与 `CHANGELOG.md`（更新记录）。不改保险库格式、加密参数与 WebDAV 同步语义。

### 新增

- **GitHub 私有仓库同步**：`vault_sync::GitProvider` 按仓库地址主机名识别平台（`github.com` 及其子域 → GitHub，其余沿用 GitCode / GitLab 系），认证头分别用 `Basic base64("x-access-token:<PAT>")` 与 `Basic base64("oauth2:<token>")`；GitHub 的 `Bad credentials` / `Support for password authentication was removed` 等报错映射为中文提示。仓库地址校验、DPAPI 令牌存储与「令牌不落盘、不写 `.git/config`」的边界不变。
- **手动同步写入仓库文档**：每次手动上传或恢复旧版时，在同一个提交里一并写入仓库根目录的 `README.md`（仓库内容、当前状态、安全说明与恢复步骤）与 `CHANGELOG.md`（更新记录，最新在前，最多 20 条）；`.vault` 没变化时不会产生只改文档的提交，版本历史仍只由改过 `.vault` 的提交组成。
- **文档脱敏（`vault_sync::repo_docs`）**：设备标识只保留前 4 位字母数字 + `****`（短于 6 位写「已隐藏」）；只写版本号、UTC 时间、字节数、受控动作标签与短提交哈希，不搬运旧提交的原始说明；不写本机路径、Windows 用户名、主机名、邮箱、令牌或仓库地址凭据；控制字符清除、反引号替换、表格竖线转义。新提交的提交说明同样只写掩码设备标识（`vault: update rev N · 3f2a****`），完整设备 UUID 不再进入仓库提交历史。
- **界面**：同步页页签改为「Git 仓库（GitCode / GitHub）」，配置完成后按识别到的平台显示 GitHub / GitCode 徽章；仓库地址与令牌输入框按平台给出对应占位提示；状态接口新增 `provider` 字段（`github` / `gitcode`）；「怎么同步的」补充仓库文档与脱敏说明。

### 变更

- **版本号统一升到 0.7.0**：`package.json` / `package-lock.json` / `tauri.conf.json` / `src-tauri/Cargo.toml` / workspace `Cargo.toml` / `Cargo.lock` / `extension/manifest.json` / `extension/manifest.firefox.json` 全部对齐，桌面端与插件继续同号发行。

### 测试

- `vault_sync`：新增 `repo_docs` 6 项单测（设备掩码、UTC 换算含闰日、短哈希过滤、README / 更新记录脱敏与转义、空记录），`git` 新增平台识别 / 认证头单测，并在本地裸仓库 roundtrip 中验证 README.md、CHANGELOG.md 与 `.vault` 落在同一提交、密文未变不产生空提交、文档路径同样禁止 `.git` / 越界。
- `vaultine`：新增 `git_sync` 3 项单测（提交说明里的设备标识掩码、历史提交说明只归类不搬运文本、文档路径固定为仓库根目录）。

### 文档

- 新增 `docs/20270101-Git同步-GitHub支持与仓库文档.md`：平台识别与认证头、仓库文档生成与脱敏规则、测试与限制。
- README 更新功能列表、使用指南第 4 节、安全与隐私、已知限制与文档索引。

## v0.6.1 · 自动化发布流水线 · 2027-01-01

`PATCH`：只改构建与发布链路，不动程序功能、保险库格式与扩展行为。

### 新增

- **dev 全量测试门禁**：`.github/workflows/ci.yml` 在 `dev` 与任意功能分支的每次 push、指向 `main` / `dev` 的 PR 上跑全量 `preflight.ps1`（版本号一致性、`tsc --noEmit` + `vite build`、Rust 全量单测、release 零告警编译、`cargo audit` / `npm audit`、签名状态提示），失败时把输出末尾写进 job summary 与 workflow 注解。
- **dev → main 自动合并**：`.github/workflows/release.yml` 监听 CI 完成事件，只有 `dev` 分支 push 触发且结论为 success 时才用 `merge --no-ff` 合并进 `main` 并推送；PR 触发的 CI、其他分支一律不合并。
- **main 构建、打包与发 tag**：`main` 上重跑全量测试后编译 NSIS 安装包、执行 `scripts/pack.ps1 -Target All`，校验 6 个资产齐全，用 `gh` 创建（或覆盖）GitHub Release 与标注 tag。
- **GitCode 同步发布**：`scripts/sync-gitcode.ps1` 把 `main` 与 tag 推到 GitCode，按 GitCode API v5 创建/更新 Release（标题与正文取自本文件），再逐个大文件上传资产；同名附件已存在则跳过，令牌只从 `ATOMGIT_TOKEN` 读取、经 `insteadOf` 临时注入，不落盘。
- **`scripts/release-notes.ps1`**：从本文件按版本抽取 Release 标题与正文，标题约定为 `## vX.Y.Z · 版本名 · YYYY-MM-DD` 三段式，缺省时退化为 `Vaultine X.Y.Z`。

### 变更

- **版本号统一升到 0.6.1**：`package.json` / `package-lock.json` / `tauri.conf.json` / `src-tauri/Cargo.toml` / workspace `Cargo.toml` / `Cargo.lock` / `extension/manifest.json` / `extension/manifest.firefox.json` 全部对齐，桌面端与插件继续同号发行。
- **`preflight.ps1` 增加 Firefox 清单版本校验**：`extension/manifest.firefox.json` 原先只在 `pack.ps1` 打包时才校验，0.6.1 首次发版因此出现「测试全绿、打包失败」；现在测试阶段就会拦住版本漂移。
- **`main` 不再跑 `ci.yml`**：`main` 的测试、打包与发版统一由 `release.yml` 负责，同一提交不会重复跑两遍流水线。

### 文档

- `docs/05-开发与构建.md` 第八节按新链路重写：触发条件、四个作业的顺序与门禁、GitCode 令牌配置、失败排查入口。
- README 徽章改为 CI（dev 分支）+ Release 双徽章，参与贡献段改为说明「dev 测试通过自动合并并双平台发版」。

## v0.6.0 · 2027-01-01

`MINOR`：新增 Git 仓库同步（GitCode）功能，不改保险库格式、WebDAV 同步语义与加密参数。

### 新增

- **Git 仓库同步（GitCode）**：同步页新增「WebDAV / 坚果云」「Git 仓库（GitCode）」两个页签；Git 仓库模式把加密后的 `.vault` 作为一个文件提交到 HTTPS Git 仓库（如 GitCode 私有仓库），提交历史即版本历史，可加载并恢复任意一版（恢复会生成一个新提交，不改写历史）。访问令牌经 Windows DPAPI 保存、仅在调用 `git` 联网时临时注入请求头，不写入 `.git/config`；仓库地址只接受不带凭据的 HTTPS 地址。需要本机安装 Git for Windows，初版只支持手动同步，不自动合并条目。详见 [`docs/20270101-Git仓库同步方案.md`](docs/20270101-Git仓库同步方案.md)。

### 变更

- **浏览器插件按 Edge 扩展商店规范整理**：`extension/manifest.json` 移除未使用的 `activeTab` 与 `tabs` 权限，仅保留 `nativeMessaging`、`scripting`、`storage` 与 `http://*/*`、`https://*/*` 站点权限；`bridge.js` 在连不上桌面端时的提示改为引导到桌面端「安全设置 → 浏览器插件」注册扩展 ID。
- **扩展包拆分**：`Vaultine-Extension-0.6.0.zip` 改为 Edge Add-ons / Chrome Web Store 商店提交包，只含运行所需文件（`manifest.json`、`background.js`、`bridge.js`、`content.js`、`popup.html`、`popup.css`、`popup.js` 与 4 个图标，共 11 个文件），不再混入 native host 脚本、安装说明与 Firefox 清单；新增 `Vaultine-Extension-0.6.0-unpacked.zip` 作为解压加载版（附 native host 注册脚本与安装说明）；Firefox 包同步更新 `bridge.js` 文案。`pack.ps1` 增加商店包校验：manifest 版本 / 权限白名单 / 无 `update_url` / 名称与描述长度 / 组包文件与白名单完全一致。
- **修复 Partner Center 包校验错误**：首次上传 0.6.0 提交包时 Edge Add-ons 报 `The manifest shouldn't contain the key field.`。`pack.ps1` 生成商店提交包时剥离 `manifest.json` 的 `key` 字段并以无 BOM UTF-8 写回，再校验落盘清单不含 `key` / `update_url`、为 MV3 且版本一致；解压加载版保留带 `key` 的源清单，本地扩展 ID 仍固定为 `idpikjolgodadenagichknphpbffkkhp`。重新打包并更新全部资产哈希。

### 文档

- README 按开源项目格式重构：新增居中页头、版本徽章、目录、特性概览、界面预览、快速开始、使用指南、安全与隐私、已知限制、文档索引与参与贡献；版本更新记录统一由本文件维护。
- README 的浏览器插件安装说明与资产表区分「商店提交包」与「解压加载版」，并说明商店分配 ID 需在桌面端重新登记。

### 验证与打包

- `preflight.ps1` 全量门禁通过（清空 `build-test\target` 后全量重编）：版本号 `0.6.0` 一致（`package.json` / `tauri.conf.json` / `src-tauri/Cargo.toml` / 扩展 manifest / 工作区 `Cargo.toml`）、`tsc --noEmit`、`vite build`、`build-test` 下 **150 个 Rust 单测全过**（`vault_crypto` 6 / `vault_core` 91 / `vault_bridge` 6 / `vault_sync` 31 / `vaultine` 16）、release 编译零告警、cargo-audit 无已知漏洞（`chrono 0.4.45` 与 `field-offset 0.3.6` 的告警不在 Windows 产物依赖图内）、`npm audit` 生产依赖 0 漏洞；exe 未签名仅告警。
- 安装器静默安装 / 卸载实测（为不干扰本机正在运行的 0.5.1，安装到独立测试目录 `E:\AZEApps\Vaultine-060-test`）：安装退出码 0，`vaultine.exe`（5,343,232 字节，FileVersion / ProductVersion `0.6.0`）与 `vaultine-bridge.exe`（432,128 字节，`0.6.0.0`）齐全，卸载注册项与开始菜单 / 桌面快捷方式指向正确；静默卸载后测试目录、卸载注册项、快捷方式、三处 Chromium native host 注册、native-host manifest 与 `bridge.token` 全部清空（`HKCU\Software\AZE\Vaultine` 的上次安装目录值按 Tauri 模板保留，不影响使用）；`personal.vault` 与 `hello.secret` 在安装 / 卸载前后 SHA-256 完全一致。测试后已把注册项、快捷方式、native host 与 token 原样还原，未改动本机 0.5.1 安装与运行中进程。详见 [`docs/20270101-Vaultine-0.6.0-全量测试与打包验证.md`](docs/20270101-Vaultine-0.6.0-全量测试与打包验证.md)。
- 扩展包按 Edge 扩展商店发布教程复查：`node scripts/autofill-selftest.mjs` 全部通过、`node scripts/extension-id.mjs` 仍输出 `idpikjolgodadenagichknphpbffkkhp`；商店提交包解压后 11 个文件与白名单完全一致、无 BOM、4 个 JS 通过 `node --check`、`7z t` 完整；商店包 `manifest.json` 已无 `key` 与 `update_url`（原 manifest 仅解压加载版保留 `key`）；manifest 为 MV3、权限仅 `nativeMessaging` / `scripting` / `storage`，代码无内联脚本、远程 URL、`eval` 或网络请求。
- 本地 NSIS 安装包：`Vaultine-Desktop-0.6.0-win-x64-setup.exe`，2,009,743 字节，SHA-256 `6C7147E359CC88BB0A06A1D36C928DA0764EBEE5023446BC45D00DDD6A476363`；Chromium 扩展商店提交包 22,188 字节（SHA-256 `83A2E9A14A3518BD10E730E3D1E73DEA1695C83D1C6D81979A38B13349F3B537`）、解压加载版 27,523 字节（`D743A977FBDC70B4EB34DEA8BE53A382B24B44DC91C7EA44C2A5F25D9A11DCC4`）、Firefox 扩展 27,663 字节（`0DE4FFF08A5E8EF51A2CF173966C13274C531681E0B15BCDD4EDA7627CFADA7B`）；绿色版与其余资产的哈希见 `release/SHA256SUMS.txt`。
### v0.6.0 发布记录

| 项 | 值 |
|---|---|
| tag | `v0.6.0`（annotated）→ `9ce7a6f` |
| 提交 | `9ce7a6f`（0.6.0 代码、文档与版本号合并提交） |
| Release | [Vaultine 0.6.0 · Git 仓库同步（GitCode）](https://gitcode.com/AZE-BlackCore/Vaultine/releases/tag/v0.6.0)，附件 6 个：setup / portable / Chromium 商店提交包 / Chromium 解压加载版 / Firefox 扩展 / `SHA256SUMS.txt` |
| 远端 | `main`（`9ce7a6f`）与 `dev`（`c415e08`）已推送，tag `v0.6.0` 指向 `9ce7a6f`；另保留 `feature/harmonyos-pc` 长期分支 |
| 安装包 | `6C7147E359CC88BB0A06A1D36C928DA0764EBEE5023446BC45D00DDD6A476363`（2,009,743 字节） |
| 绿色版 | `D797AE2B427405843F187D5DE51333F29D0201086E82B97FF6FF78530B4705FB`（3,179,373 字节） |
| Chromium 扩展（商店提交包） | `83A2E9A14A3518BD10E730E3D1E73DEA1695C83D1C6D81979A38B13349F3B537`（22,188 字节） |
| Chromium 扩展（解压加载版） | `D743A977FBDC70B4EB34DEA8BE53A382B24B44DC91C7EA44C2A5F25D9A11DCC4`（27,523 字节） |
| Firefox 扩展 | `0DE4FFF08A5E8EF51A2CF173966C13274C531681E0B15BCDD4EDA7627CFADA7B`（27,663 字节） |
| 回下载核对 | 六件经 Release 附件重新下载：五份资产字节数与 SHA-256 与 `SHA256SUMS.txt` 逐一对上，`SHA256SUMS.txt` 524 字节与本地一致 |

发布后补写本段，因此仓库里的 `CHANGELOG.md` 比 0.6.0 绿色版包内那份多这一节，`README.md` 的下载链接也改为指向本版本 tag。六份附件与其 `SHA256SUMS.txt` 仍是同一批产物，**没有重传**；核对以发布页附件与随附哈希为准。

## v0.5.1 · 2026-12-12

`PATCH`：界面迭代，不改保险库格式、同步语义与加密参数。

### 新增

- **护眼主题**：暖米纸底 + 茶绿强调色，锁屏、列表、详情、密码健康、同步、设置、关于页与移动端布局均已覆盖；
  启动首帧提前读取偏好，避免护眼模式先闪深色。
- **关于页**：展示客户端版本、构建日期、运行形态、保险库格式、KDF 参数与数据文件路径，可一键复制版本信息。
  入口在侧栏「关于」，移动端底部导航同步增加一项。

### 变更

- **主题切换移到顶栏**：密码生成器与安全设置之间新增一键切换按钮，深色时显示太阳、护眼时显示月亮；
  切换即时生效并写入本地偏好。设置弹窗里的「外观」区块同步移除，避免两个入口。

### 验证与打包

- `preflight.ps1` 全量门禁通过：版本号 0.5.1 一致、`tsc --noEmit`、`vite build`、
  `build-test` 下 144 个 Rust 单测全过、release 零告警、`npm audit` 生产依赖 0 漏洞；
  cargo-audit 使用本地 advisory 缓存（拉取更新失败），无已知漏洞。
- 安装器静默安装 / 卸载实测：安装退出码 0，`vaultine.exe` 与 `vaultine-bridge.exe` 均为 0.5.1，
  卸载退出码 0，安装目录、卸载注册项、开始菜单快捷方式、四处 native host 注册与两份 manifest 全部清空；
  `personal.vault` 在安装 / 卸载前后字节与 SHA-256 完全一致。随后已重装 0.5.1 并恢复浏览器桥注册。
- 本地 NSIS 安装包：`Vaultine-Desktop-0.5.1-win-x64-setup.exe`，1,975,253 字节，
  SHA-256 `AF7A83465AD00BC239C43632516C86191645B31C5731BC57EEF4F485B09D5853`。
  绿色版与两份插件包的哈希见 `release/SHA256SUMS.txt`。

### v0.5.1 发布记录

| 项 | 值 |
|---|---|
| tag | `v0.5.1`（annotated）→ `7815d51` |
| 提交 | `7815d51`（0.5.1 代码、文档与版本号） |
| Release | [Vaultine 0.5.1 · 护眼主题与一键切换](https://gitcode.com/AZE-BlackCore/Vaultine/releases/tag/v0.5.1)，附件 5 个：setup / portable / Chromium 扩展 / Firefox 扩展 / `SHA256SUMS.txt` |
| 远端 | `main` 与 `v0.5.1` 单一 tag，无残留特性分支 |
| 安装包 | `AF7A83465AD00BC239C43632516C86191645B31C5731BC57EEF4F485B09D5853`（1,975,253 字节） |
| 绿色版 | `3D0B05021D79C105688DE66FAEA9EB3E3CF8683AD4AEBECCDEBA6614F6D2F20D`（3,125,989 字节） |
| Chromium 扩展 | `6BE57C7FB3DB913AAC538426C8D1752EFAE11B78D63BD2BF5C514ED643D05EFF`（28,305 字节） |
| Firefox 扩展 | `063276FE745560460AF1CCD5E475A611E5D16DCF618F02831A81E036F326F39E`（27,578 字节） |
| 回下载核对 | 五件经 Release 附件 API 重新下载，字节数与 SHA-256 逐一对上 |

发布后补写本段，因此仓库里的 `CHANGELOG.md` 比 0.5.1 绿色版包内那份多这一节，
`README.md` 也多一行 Release 链接。五份附件与其 `SHA256SUMS.txt` 仍是同一批产物，**没有重传**；
核对以发布页附件与随附哈希为准。

---

## v0.5.0 · 2026-12-11

`MINOR`：同步从「整份文件二选一」升级为条目级三方合并，文件格式升到 v2；新增 Firefox 插件包。

### 新增

- **条目级三方合并**：同步时若本地与远端都改过，先按「上次同步的密文基线」做三方合并，不再一律弹「请选方向」。
  两端都改同一条时保留本机那份，远端那份变成「标题（冲突副本）」新条目；删除会以墓碑传播到另一端，
  删除之后仍有改动的条目会复活。锁屏状态下仍只搬密文，走原来的方向选择。
- **文件格式 v2**：密文载荷新增 `tombstones`（删除墓碑，最多 500 条 / 保留一年），读取接受 v1..v2，
  v1 库打开后首次保存即升级。0.4.x 读到 v2 会明确拒绝，而不是静默丢字段。
- **Firefox 插件**：新增 `Vaultine-Extension-Firefox-<版本>.zip`（Manifest V2）。与 Chromium 共用同一份代码：
  后台改 `background.html` + module，页内读取退到 `tabs.executeScript`。native host 注册脚本会额外写
  `allowed_extensions` 清单到 Mozilla 的注册位置。

### 修正

- 同步成功后统一更新基线与上次同步指纹；自动合并的结果会立即写回本地并推回远端，避免下一次同步再判成冲突。
- README 的同步说明、已知限制与 FAQ 改为与 0.5.0 实际行为一致（原先仍写「没有条目级合并」）。

### v0.5.0 发布记录

| 项 | 值 |
|---|---|
| tag | `v0.5.0`（annotated）→ `35a2bda` |
| 提交 | `35a2bda`（0.5.0 代码、文档与测试报告，15 文件 / +532 −113） |
| Release | `Vaultine 0.5.0 · 多端合并与 Firefox 插件`，资产 5 个：setup / portable / Chromium 扩展 / Firefox 扩展 / `SHA256SUMS.txt` |
| 远端 | `main` 与 `v0.5.0` 单一 tag，无残留特性分支 |
| 安装包 | `D5AA2EBEB9D3C448A5B18A100D97A298AAFDAA4E0D5701361828CE9C047CB59D`（1,970,238 字节） |
| 绿色版 | `6D7E4E466E2AE3A7A488DAFA7B8259108E268EEA9F1D196B845D8250E5146859`（3,118,070 字节） |
| Chromium 扩展 | `604678C43A6412F5CA380F630507D8A3E392FFAAAF3883BE87538AF86227C9E0`（28,306 字节） |
| Firefox 扩展 | `012A4DDCE9C2C443A8D991696A421DF4D84BC452F84B3CC54E2604BA26DD0320`（27,578 字节） |
| 回下载核对 | 五件重新下载后 SHA-256 逐一对上；setup 内嵌 / 绿色版 / 装机三处 `vaultine.exe` 字节一致 |
| 本版修掉的发布问题 | 0.4 卸载钩子不清理 Firefox native host；0.5 `PREUNINSTALL` 已补删 Mozilla 注册项与 `io.vaultine.bridge.firefox.json` |

### 资产修订（0.5.0）

发布后补写本段，因此仓库里的 `CHANGELOG.md` 比 0.5.0 绿色版包内那份多这一节。
五份附件与其 `SHA256SUMS.txt` 仍是同一批产物，**没有重传**；核对以发布页附件与随附哈希为准。

---
## v0.4.0 · 2026-12-11

`MINOR`：新增「不在电脑前时自动锁定」与全局唤出；`.vault` 文件格式仍是 v1，
新增的 `password_history` 字段用 `serde(default)` 兼容，**旧库照常打开、旧库里的条目历史为空**。

### 安全性

- 锁屏（Win+L）、切换用户、休眠、关屏这四种情况会立刻擦掉内存里的密钥并把界面退回锁屏。
  之前只有「空闲 10 分钟」这一条，合盖带走或按 Win+L 之后库还开着，是个真实的缺口。
- 实现方式是自建一个隐藏顶层窗口收 `WM_WTSSESSION_CHANGE` / `WM_POWERBROADCAST` / `WM_SYSCOMMAND(SC_MONITORPOWER)`，
  不走插件：这样能精确区分四种原因，也能在注册热键失败时把系统错误码翻成人话。
- 这条**不提供开关**，也不写进设置项里让用户关掉——安全边界不该由「有没有勾某个选项」决定。

### 新增

- 全局唤出：默认 `Ctrl+Alt+V`，按下即把窗口顶到前台；锁着时焦点落在主密码框，解锁后落在搜索框。
  可在「安全设置 · 唤出与离开」里换热键，被别的程序占用时会明确报错并**保留原来那个键**。
- 条目级改密历史：改密码时自动记下上一个口令，单条最多 5 条，详情页可展开查看 / 逐条复制。
  导出 CSV / JSON 时一律剔除，避免「导出不含密码」的文件反而把旧口令带出去。
- 密码生成器新增「口令短语」模式：800 个常见英文短词、4–12 个词、分隔符可选，8 词约 77 bit。

### 修正

- 默认热键原定 `Ctrl+Shift+Space`，实测在本机已被其它程序占用（`RegisterHotKey` 返回 1409），
  默认改为 `Ctrl+Alt+V`；改键失败时会把旧键装回去，不会出现「改了一次键，唤出彻底没了」。
- 锁屏页的主密码框加了自动聚焦：启动与热键唤出后不用先点一下才能打字。

### 发布回写

- 见文末「v0.4.0 发布记录」。

---

## v0.3.1 · 2026-12-11

本版本只做体验与分发层面的收尾，功能与文件格式不变，0.3.0 的 `.vault` 库可直接打开。

### 启动体验

- 启动时的**空黑窗**和**白闪**去掉了：窗口原先在 0.5s 就显示、但 WebView2 要 2~3s 才画出
  第一帧，中间一直是黑窗；现在改为首帧绘制后才显示窗口，第一次出现即完整界面。
- 托盘图标与浏览器桥从启动阻塞路径移到首帧之后（原先合计约 0.8s 压在首帧之前）。
- 锁屏时不再渲染背后那棵主界面子树；状态未读回时按钮显示「正在读取保险库…」，
  不再误报「正在派生密钥…」。
- 本机实测：窗口从「0.5s 出现空黑窗、4.1s 才见内容」变为「2.4s 直接出现完整界面」。

### 分发与文档

- 绿色版不再整份打入 `docs/`：只带 `docs\*.md` 与被 README 引用的截图，且截图转为 webp
  （11 张 2.43 MB → 373 KB）。绿色版从 8,028,778 字节降到 2,892,181 字节（-64%），README 里的图仍然都在。
- `pack.ps1` 增加一条自检：README 引用的截图必须真的在包里，缺一张就拒绝出包。
- README 修正「自动锁定每 20 秒检查一次」的过期描述——实现早已改成按截止时间睡眠，误差在秒级。

### 安装与卸载

- 修掉卸载残留：`WebView2Loader.dll` 不在 tauri 的卸载清单里，之前卸载会留下这一个 dll 和一个空目录；
  现在在 `nsis/hooks.nsh` 的 `NSIS_HOOK_POSTUNINSTALL` 里补删，实测卸载后安装目录完全消失。
- `vaultine-bridge.exe` 随主程序重编到 0.3.1（0.3.0 的桥属性是 `0.3.0.0`），体积 432,128 → 317,952 字节。

### 发布回写

- 提交：`9b166ff`（启动优化）、`e1e868b`（路线图）、`b88cb8c`（0.3.1 收尾）；tag `v0.3.1` 指向 `b88cb8c`。
- 资产（`release/` 与 Release 同源，已回下载核对哈希一致）：
  - `Vaultine-Desktop-0.3.1-win-x64-setup.exe` 1,815,880 字节 · `BD98D6E2B9C4429CE1793EF31582B20C7B2438E451F151C33CB5F206F4E581AA`
  - `Vaultine-Desktop-0.3.1-win-x64-portable.zip` 2,892,181 字节 · `3E1819DC481AFBB119776EB2B6838FC3FD616EFFDC2AD1FBA26A65D66F812457`
  - `Vaultine-Extension-0.3.1.zip` 26,489 字节 · `F7C455B21CC0B3DDD37537C374CF3EFEDC32D2C0DBDF532F9498E3F1222631CD`
  - `SHA256SUMS.txt` 315 字节 · `58DD3298BA8E76521EB4DB1346F77574BC3E304DDAFCCBFF3544C6093C5667C2`
- 安装包内嵌 / 绿色版 / 安装后三处 `vaultine.exe` 字节一致：`D9FA3F8041783AE6F11778DE09213D193EEB3F56BB60BB11AEAFFA10C498177D`。

---

## v0.3.0 · 2026-12-09

首个正式发布版本（含此前累积的功能）。桌面端与插件均为 0.3.0。

### 功能

- **本地优先的密码库**：单个加密 `.vault` 文件，Argon2id 派生 + ChaCha20-Poly1305，主密码不落盘。
- **从 Bitwarden 搬家**：支持 Bitwarden 的 JSON / CSV 导出、本程序导出的 JSON 与通用 CSV；
  按内容识别格式，文件夹映射成标签，`login.uris[]` 转成多 URL，`otpauth://` 转 TOTP，隐藏字段进备注。
- **WebDAV 同步**：手动 / 定时（15/30/60 分钟），冲突不自动合并而是停下来让人选方向。
- **密码安全体检**：弱密码、重复使用、久未更换、HIBP 泄露检测（k-anonymity，只发 SHA-1 前缀）。
- **Windows Hello 辅助解锁**（可选）、TOTP、密码生成器、浏览器插件自动填充。
- **历史版本**：每次写盘前留一份完整快照，保留最近 5 份，可预览与回滚。

### 本版修复与加固

- 标题栏最小化 / 最大化 / 关闭三键的状态改为多路状态源，兜住挂载竞态。
- 同步上传覆盖远端前，先把远端那一版写入 `history\`（`-remote` 后缀），留底失败即中止上传。
- 改主密码后自动把 `history\` 下的旧备份用新密码重加密，改密不再让历史版本失效。
- `vaultine-bridge.exe` 补上 Windows 版本资源。
- 绿色版 zip 与安装包现在装的是**同一份** `vaultine.exe` 字节。
- 依赖：`serde_json` 升到 1.0.157（修复 `RUSTSEC-2026-0649/0650/0659`），`serde` 升到 1.0.230（原版本已被撤回）。

### 资产

| 文件 | 大小 | SHA-256 |
|---|---|---|
| `Vaultine-Desktop-0.3.0-win-x64-setup.exe` | 1,928,051 字节 | `B60DC1924C83AAC91442CA9A76498A70DAFA6DD4889CCB4D615C16AE066C3B65` |
| `Vaultine-Extension-0.3.0.zip` | 26,485 字节 | 见 `SHA256SUMS.txt` |
| `Vaultine-Desktop-0.3.0-win-x64-portable.zip` | 见 `SHA256SUMS.txt` | 见同文件 |

验收记录：[20261209-Vaultine-0.3.0-全量测试与打包验证.md](docs/20261209-Vaultine-0.3.0-全量测试与打包验证.md)

两个 zip 每次重打包都会因归档时间戳换哈希（内容不变），且它们内嵌本文件，写死哈希会自指；
完整三行哈希以仓库 `release\SHA256SUMS.txt` 与 Release 页面为准。

### 已知限制

见 [README「八、已知限制」](README.md#八已知限制)。最需要留意的一条：exe 未数字签名，
安装时可能提示「未知发布者」，请用上面的哈希自行校验。

### 发布回写

| 项 | 值 |
|---|---|
| tag | `v0.3.0`（annotated） |
| 提交 | `751da92`（发布说明与验收报告），其代码基线为 `226b316` |
| Release | `v0.3.0 · 本地优先的 Windows 密码管理器`，资产 4 个：两个桌面包、一个插件包、`SHA256SUMS.txt` |
| 远端 | `main` 分支 + 单一 tag，无残留特性分支 |
| 资产哈希 | 以 `release\SHA256SUMS.txt` 与 Release 页面上传的文件为准 |

绿色版 zip 与插件 zip 每次重打包都会换哈希（归档时间戳），而 zip 内又嵌着本文件——
把这两个哈希写死在这里会形成自指循环。因此本文件只固定安装包的哈希（那是一次 `tauri build` 的产物，
之后仅复制改名），另两个一律指向 `SHA256SUMS.txt`。

### 资产修订（0.3.0）

发布后往本文件补了这一节「发布回写」，于是仓库文档比 0.3.0 包内那份多出一节。
GitCode 的 Release 不支持替换同名资产（`gc release upload` 对已存在的名字是静默跳过），
因此**没有重传资产**，避免出现「页面写一套哈希、附件是另一套」的情况。

处置：`release\` 目录已按发布页上的三份资产复原，所以本地 `SHA256SUMS.txt` 与发布页一致；
包内 CHANGELOG 缺的这一节属于已记录在案的资产修订，下一个版本会自然对齐。
任何核对一律以发布页附件与随附的 `SHA256SUMS.txt` 为准。
### v0.4.0 发布记录

| 项 | 值 |
|---|---|
| tag | `v0.4.0`（annotated）→ `fa1d8e6` |
| 提交 | `fa1d8e6`（0.4.0 全套代码与文档，28 文件 / +1509 −62） |
| Release | `v0.4.0 · 不在电脑前时自动锁定`，资产 4 个：setup / portable / extension / `SHA256SUMS.txt` |
| 远端 | `main` 与 `v0.4.0` 单一 tag，无残留特性分支 |
| 安装包哈希 | `C0FE8F2292AD3524F1675B8789D13780DCFC0B15E765E4E4FFC75AD45CADED19`（1,837,497 字节） |
| 绿色版 / 插件哈希 | 见 Release 附件与 `release\SHA256SUMS.txt`（每次重打包都会变） |
| 回下载核对 | 四件重新下载后哈希逐一对上，`bridge` 与 `vaultine.exe` 三处字节一致 |

### 资产修订（0.4.0）

发布后补了本段（提交哈希、tag 指向、回下载结果），因此仓库里的 `CHANGELOG.md` 比 0.4.0 绿色版包内那份多这一节。
GitCode 不支持替换同名资产，所以**没有重传**；四份附件与其 `SHA256SUMS.txt` 仍是同一批产物，核对以发布页附件为准。
同一模式在 0.3.0 出现过一次，0.4.0 沿用了「发布后回写 + 记录修订」的做法，不再为一行记录重打整包。
