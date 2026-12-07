# Vaultine · 本地优先的密码管理器

> 版本 **0.1.0**（开发中）｜ 仓库 `git@gitcode.com:AZE-BlackCore/Vaultine.git`
> 技术栈：Tauri 2 + Rust（Argon2id / ChaCha20-Poly1305）+ React 18 + TypeScript + Vite

Vaultine 是一款**本地优先**的 Windows 桌面密码管理器：主数据源是磁盘上的单个加密 `.vault` 文件，
不注册账号、不依赖云端；同步是未来的可选插件，且只上传加密后的文件本体。

## 一、现在能做什么

| 能力 | 说明 |
|---|---|
| 建库 / 解锁 / 锁定 | 主密码派生文件密钥，解锁后明文只在本进程内存里；空闲 10 分钟自动锁 |
| 条目管理 | 标题、账号、密码、网址、备注、标签、收藏，支持新建 / 编辑 / 删除 |
| TOTP | 内置 RFC 6238 计算，验证码按 30 秒刷新，不依赖外部库 |
| 密码生成器 | 长度与字符集可选，随机源来自 Rust 侧 CSPRNG；扩展复用同一份实现 |
| 密码安全检测 | 逐条算强度与熵，标出弱口令 / 常见口令 / 重复 / 近似复用 / 一年未改 / 明文 HTTP；可一键向 Have I Been Pwned 比对是否已泄露（只发 SHA-1 前 5 位） |
| 更换主密码 | 顶栏齿轮 → 安全设置；旧密码必须校验（锁定态、解锁态都一样），换完旧密码即刻失效 |
| 历史版本回滚 | 每次保存前把上一版整份留进 `history/`（最多 5 份），可在安全设置里一键退回 |
| 导入 / 导出 | 导出 CSV / JSON（默认不含密码，含密码须显式开关）；导入常见中英文表头的 CSV，按「标题 + 账号」判重 |
| 托盘常驻 | 关闭窗口默认收进托盘（可改成直接退出），托盘菜单：显示窗口 / 锁定保险库 / 退出 |
| 浏览器插件（Chromium） | 在登录页一键填充；新登录可存回保险库（须桌面端确认）；注册页可生成强密码并填入。密码只在本机流转，见「五、浏览器插件」 |
| WebDAV 同步 | 整份加密文件与远端对比后上传 / 下载，冲突时让你选方向而不是替你决定。只传密文，见「六、WebDAV 同步」 |
| Windows Hello 解锁 | 默认关闭；在主密码校验通过后于安全设置里开启，之后锁屏可改用指纹 / 人脸 / PIN。文件密钥由 DPAPI 绑定当前 Windows 账户存放。**只是主密码的辅助登录方式：不能用它创建保险库、重建密钥或恢复历史版本**，见「七、数据与安全模型」 |
| 桌面交互 | 无边框窗口、自绘标题栏、列表 / 详情双栏；≤860px 自动切移动布局 |
| 纯浏览器演示 | `npm run dev` 下不依赖 Rust，用内存 mock 走通全部界面（标注「演示模式」） |

数据位置：`%APPDATA%\io.vaultine.desktop\vaults\personal.vault`（同目录 `history\` 下是最近 5 份历史版本）。
**备份就是复制这个文件**；它是自包含的，头部带 KDF 参数与 salt，换机器只要记得主密码。

## 二、当前完成度

| 模块 | 状态 |
|---|---|
| `crates/vault_crypto`（Argon2id 派生 + ChaCha20-Poly1305 AEAD + 内存零化） | ✅ 已实现，6 个单测 |
| `crates/vault_core`（.vault 格式、条目 CRUD、快照、历史版本、密码强度与安全体检、TOTP、CSV/JSON 编解码、网址匹配、密码生成） | ✅ 已实现，57 个单测 |
| `crates/vault_bridge`（Native Messaging 协议 + `vaultine-bridge.exe`） | ✅ 已实现，6 个单测 |
| `crates/vault_sync`（WebDAV 客户端、六种情形的同步决策、配置与进度、HIBP 泄露比对） | ✅ 已实现，24 个单测 + 26 项端到端实测 |
| Tauri IPC 命令层（33 个命令，含 `clipboard::copy_secret`、5 个同步命令、4 个 Hello 命令、`breach_check` 与 3 个 native host 命令） | ✅ 已实现 |
| React 前端（解锁 / 列表 / 详情 / 编辑 / 密码健康 / 同步 / 生成器 / 安全设置 / 导入导出 / 窗口行为 / 插件保存确认） | ✅ 已实现，桌面与移动布局 |
| 浏览器扩展 `extension/`（MV3，Chromium，0.3.0） | ✅ 代码完成、独立打包为 `Vaultine-Extension-0.3.0.zip`；手动填充、生成密码已实测；按站点自动填充需人工在浏览器里验证，见第五节 |
| 构建（debug + release）与 93 + 12 个单测 | ✅ 全绿，见 [构建与验证记录](docs/03-构建与验证记录.md) |
| 发版门禁 `scripts/preflight.ps1` | ✅ 一条命令跑完七项检查 |
| S3 / 对象存储、定时自动同步、Firefox 扩展、KeePass `.kdbx` 导入 | ⏳ 二期，界面已占位 |

## 三、目录结构

```text
23-Vaultine/
├── src/                     # React 前端（Vite）
│   ├── components/          # LockScreen / Sidebar / DetailPanel / HealthView / SettingsModal / PortabilityModal …
│   ├── api.ts               # IPC 封装（浏览器下退化为内存 mock）
│   ├── format.ts            # 时间格式化、强度展示、剪贴板封装
│   ├── styles.css           # 设计样式（含 860px 移动端断点）
│   └── App.tsx              # 状态编排
├── src-tauri/               # Tauri 应用与 IPC 命令
│   ├── src/lib.rs           # 19 个业务命令 + 5 个同步命令 + 3 个 native host 命令 + 注册 clipboard::copy_secret
│   ├── src/sync.rs          # WebDAV 同步命令层：DPAPI 凭据、原子写、覆盖后重置内存库
│   ├── src/bridge.rs        # 浏览器桥：命名管道服务、token 鉴权、origin 二次校验、保存确认队列
│   ├── src/tray.rs         # 托盘常驻：关闭收进托盘、菜单（显示 / 锁定 / 退出）
│   ├── src/single_instance.rs  # 命名互斥体单实例 + 窗口唤起
│   ├── src/clipboard.rs     # 敏感文本剪贴板（写入 / 比对 / 到期清除）
│   └── tauri.conf.json      # 窗口、CSP、打包配置
├── crates/
│   ├── vault_crypto/        # 纯密码学，无 IO
│   ├── vault_core/          # 保险库格式与业务模型，不依赖 Tauri
│   ├── vault_bridge/        # Native Messaging 协议 + vaultine-bridge.exe（不依赖 Tauri）
│   └── vault_sync/          # WebDAV 客户端 + 同步决策（不依赖 Tauri，可单测）
├── extension/               # Chromium 扩展（MV3，原生 ES module，无构建）
│   ├── manifest.json        # MV3；content.js 常驻（自动填充，默认关）
│   ├── bridge.js            # 唯一的 native 通道
│   ├── background.js        # service worker，转发可能超时的请求
│   └── popup.js / .html / .css
├── scripts/
│   ├── preflight.ps1        # 发版前门禁（含依赖漏洞扫描与打包）
│   ├── install-native-host.ps1    # 注册 Native Messaging host（Chrome / Edge / Chromium）
│   ├── uninstall-native-host.ps1  # 撤销注册
│   ├── bridge-selftest.mjs  # 模拟浏览器，直连 bridge 验证协议
│   ├── fake-webdav.mjs      # 本地假 WebDAV（PROPFIND/GET/PUT/MKCOL + Basic 认证），用于同步实测
│   ├── sync-e2e.mjs         # 同步端到端实测：真跑桌面端 + 假 DAV，26 项检查
│   ├── generate-selftest.mjs # 生成密码端到端实测：真跑桌面端 + bridge，18 项检查
│   ├── cdp-eval.mjs         # 对运行中的 WebView2 执行 JS（调试 IPC / 布局）
│   └── cdp-shot.mjs         # 通过 CDP 截图（须旧版 --headless + --force-device-scale-factor=1）
├── docs/                    # 架构、格式规范、构建记录、安全审计、截图
├── build-debug/             # 开发编译（CARGO_TARGET_DIR）
├── build-test/              # 发版前全量测试
├── build/                   # 正式版编译 / 打包
└── release/                 # 正式发包目录（含 history/）
```

## 四、开发与构建

前置：Node ≥ 18、Rust 稳定版（`rust-toolchain.toml` 已固定 channel，rustup 会自动切换）、
以及一套 C 工具链（MSVC 或 MinGW 任选其一，需在 `PATH` 中）。

前端：

```powershell
npm install
npm run dev          # 纯浏览器调试，内存 mock，数据不落盘
npm run tauri:dev    # 桌面端联调（Vite 热更新 + Tauri 窗口）
npm run build        # tsc --noEmit + vite build
```

Rust 侧，在项目根执行（`vaultine` 是 workspace 成员）：

```powershell
cargo test -p vault_crypto -p vault_core -p vault_bridge -p vault_sync   # 单元测试（85 个）
cargo build -p vaultine --release          # 正式版编译
cargo build -p vault_bridge --release      # 浏览器桥（须与 vaultine.exe 同目录）
```

浏览器插件不需要构建：`extension/` 目录本身就是加载单元，改完在 `chrome://extensions`
里点一下「刷新」即可。

构建产物目录由 `CARGO_TARGET_DIR` 控制。本项目约定三个并列目录，避免开发增量产物污染发版构建：
`build-debug`（日常开发编译）、`build-test`（发版前全量测试）、`build`（正式版编译）。
`scripts/preflight.ps1` 会自动设置，手动编译时也可自行指定：

```powershell
$env:CARGO_TARGET_DIR="$PWD\build\target"
cargo build -p vaultine --release
```

`release/` 是唯一的发包出口，里面的包只能由 `build` 的产物打出。

### 发版：桌面端与插件端分开打包

两端分成两个独立资产，版本号互不绑定：

| 资产 | 版本来源 | 内容 |
|---|---|---|
| `Vaultine-Desktop-<ver>-win-x64-setup.exe` | `package.json` | NSIS 安装包，装完即有 `vaultine.exe` 与 `vaultine-bridge.exe` |
| `Vaultine-Desktop-<ver>-win-x64-portable.zip` | 同上 | 绿色版：两个 exe + `README.md` + `docs/` + 安装说明 |
| `Vaultine-Extension-<extver>.zip` | `extension/manifest.json` | 插件包：`extension/` 原样 + native host 注册脚本 + 安装说明 |

分开的理由很实际：桌面端是重量级 Rust 二进制、要过安装器实测，插件是纯前端文件、改一行就得让用户重新加载。
合成一个包会让「插件只改了一行」也逼着重新发安装包，版本号还会互相绑架。

```powershell
pwsh -File scripts\pack.ps1                     # 两端都打
pwsh -File scripts\pack.ps1 -Target Desktop     # 只打桌面端
pwsh -File scripts\pack.ps1 -Target Extension   # 只打插件端
pwsh -File scripts\preflight.ps1                # 只跑发版门禁，不打包
pwsh -File scripts\preflight.ps1 -Pack          # 门禁 + 桌面端打包
```

打包脚本做三件事：按版本号命名产物、把超过 5 个的旧版本移进 `release\history\`、重算
`release\SHA256SUMS.txt`（覆盖 release 根下所有资产，不再只有一行）。

`preflight.ps1` 依次做六件事：①桌面端三处版本号一致性（插件版本单独校验格式，不要求对齐）
②`tsc --noEmit` + `vite build` ③`build-test` 下全量单测 ④`build` 下 release 编译并断言零告警
⑤`cargo audit` + `npm audit` ⑥签名状态检查，⑦可选打包。
脚本按名字在 `PATH` 里找 `cargo` / `node` / `npm` / `cargo-audit`，找不到时才回退到脚本顶部记录的
本地固定路径，所以换机器只要工具在 `PATH` 中就能直接用。

依赖扫描有三个坑已经踩过并写进脚本：`cargo-audit` 要在 workspace 根跑（`Cargo.lock` 在那儿，
在 `src-tauri` 里跑报 `Couldn't load Cargo.lock`）；它的 `--json` 必须重定向到文件再解析
（stderr 上的进度信息一合并就把 JSON 弄坏）；`npm audit` 必须显式加 `--registry=https://registry.npmjs.org`
（npmmirror 不实现该接口会返回 404）。拉不到 advisory-db 时脚本退到本地缓存并明确告警，不会静默跳过。

打出来的包留在 `release/`，**不入库**；对外分发的包走 GitCode Release 附件，配合 `SHA256SUMS.txt` 校验。

### 安装包（NSIS）

```powershell
$env:CARGO_TARGET_DIR="$PWD\build\target"
npx tauri build --bundles nsis
```

产物在 `build\target\release\bundle\nsis\Vaultine_<版本>_x64-setup.exe`，由 `pack.ps1` 复制成
`release\Vaultine-Desktop-<版本>-win-x64-setup.exe`。
`bundle.resources` 把 `vaultine-bridge.exe` 一并塞进安装目录——bridge 是桌面端的一部分，
插件装不装都不影响它存在；少这一步，用户装完安装包还得自己找 bridge 复制过去。
配置是 `installMode: currentUser`、语言 `SimpChinese`、`publisher: AZE`，装到 `%LOCALAPPDATA%\Vaultine`，
不需要管理员权限，也不写 `Program Files`。

**0.1.0 实测（本机 Windows，2026-12-06）**：静默安装 `setup.exe /S` 约 3 秒、退出码 0 →
安装目录 3 个文件（`vaultine.exe` / `uninstall.exe` / `WebView2Loader.dll`）→ 开始菜单与桌面各一个 `Vaultine.lnk` →
卸载注册表项 `DisplayName=Vaultine`、`DisplayVersion=0.1.0`、`Publisher=AZE` → 启动一次进程正常 → `uninstall.exe /S` 退出码 0 →
安装目录、两个快捷方式、注册表项全部清除，`%APPDATA%\io.vaultine.desktop` 下的保险库**保留未动**（SHA-256 前后一致）。
详细记录见 [全量测试与打包验证报告](docs/20261206-Vaultine-0.1.0-全量测试与打包验证.md)。

打包两个前置条件（首次在本机打包时踩过）：

1. `tauri build` 会去 GitHub 下载 NSIS 与 `nsis_tauri_utils`。GitHub 直连超时的环境需要先手动把
   `nsis-3.13.zip` 解压到 `%LOCALAPPDATA%\tauri\nsis-3.13`（注意**不要**预先建 `tauri\NSIS` 目录，
   否则 bundler 重命名解压目录时会报 `拒绝访问 (os error 5)`）。
2. 改了 `bundle.publisher` / `copyright` / `description` 会触发 `tauri-winres` 重生成 Windows 资源，
   它只认裸名 `windres` 与 `gcc`。MinGW 若只提供带三元组前缀的版本，需要在 `bin` 下补两个同名别名，
   否则报 `NotAttempted("windres")`。

### 构建踩坑记录

这几条是在 Windows + GNU 工具链上实际撞到的，换环境前值得先看一眼：

1. **工具链版本**：某些环境自带的 `rustc` 版本低于 `tauri-utils 2.11` 要求的 1.92，
   而报错信息不会直说。项目根 `rust-toolchain.toml` 固定了 `channel = "stable"`，rustup 会在本目录自动切换。
2. **crate-type 只用 rlib**：`src-tauri/Cargo.toml` 中 `crate-type = ["rlib"]`。mingw 链接 cdylib 会报
   `export ordinal too large`，桌面端不需要 staticlib/cdylib（那是移动端用的）。
3. **必须启用 custom-protocol**：`default = ["custom-protocol"]`，否则 exe 会去连 `localhost` 开发服务器，
   界面显示「拒绝连接」。
4. **CSP 与内联样式**：`tauri.conf.json` 的 `style-src` 需保留 `'unsafe-inline'`，Vite 注入的样式才能生效。
5. **不要在 setup 里运行时改窗口尺寸**：高 DPI（如 200%）下会被压成 3×3，尺寸一律交给 `tauri.conf.json`。
6. **`windows-sys` 需要裸名的 binutils**：`interprocess`（浏览器桥用）间接依赖它，编译期要 `dlltool`
   生成 import library，而 `dlltool` 自己还要调 `as`。MinGW 只提供 `x86_64-w64-mingw32-*` 前缀版本，
   要把 `dlltool` / `as` / `ar` / `ld` / `objdump` / `objcopy` 复制成裸名，并保证该 `bin` 目录在 `PATH` 里，
   否则报 `error calling dlltool 'dlltool.exe': program not found` 或 `dlltool could not create import library`。
7. **`ureq` 的 `native-tls` 不启用 TLS 后端**：它只提供「把 `native_tls::TlsConnector` 传进去」的能力，
   不显式 `.tls_connector(...)`，所有 `https` 请求都会报 `no TLS backend is configured`。
   `crates/vault_sync` 里 WebDAV 与泄露比对两处都必须显式配置，否则只有 `http://` 能用。

## 五、浏览器插件（Chromium）

`extension/` 是一个 Manifest V3 扩展。它自己**不存任何凭据**，每次填充都现问桌面端，密码只在
「用户点了一下 + 域名匹配 + 保险库已解锁」三个条件同时成立时才从主进程出来。

**安装分两步**（开发期）。用打包好的 `release\Vaultine-Extension-<版本>.zip` 时，第 1 步改成
「先解压到一个固定目录，再选那个目录」——浏览器是按目录加载的，解压后别删。

1. Chrome / Edge 打开 `chrome://extensions`（Edge 是 `edge://extensions`），开「开发者模式」，
   点「加载已解压的扩展程序」，选插件目录，记下卡片上显示的 32 位扩展 ID。
2. 打开桌面端 → **安全设置 → 浏览器插件** → 把 ID 填进对应浏览器那一行 → 「注册到浏览器」。

   三个浏览器加载**同一个插件目录**时 ID 是同一个，填 Chrome 一行后点「一键复制到另外两个」即可；
   某个浏览器装的是商店版或另一份副本时 ID 不同，就填在它自己那一行。三者指向同一份 manifest、
   同一个 `vaultine-bridge.exe`，也就是共用同一个桌面端和同一份保险库。

   桌面端会写好 manifest，并在 Chrome / Edge / Chromium 三个 HKCU 根键各登记一次，
   **不需要管理员权限**；界面会实时显示三个浏览器各自的注册状态、bridge 是否在位，
   以及当前 manifest 里放行了哪几个 ID。改动后覆盖写入（最多三个 ID，不做追加）；
   不想要了直接「撤销注册」。**浏览器需要重启**才会重新读注册表。

![安全设置里的浏览器插件区块：三个浏览器各一行 ID，注册后显示已放行的 ID 与三个 ✓](docs/screenshots/native-host-registered.png)

习惯命令行或要做自动化时，`scripts\install-native-host.ps1 -ExtensionId <ID>` 仍然可用，
做的事和界面里那一下完全相同。

`vaultine-bridge.exe` 与 `vaultine.exe` 同目录即可：安装包通过 `bundle.resources` 把 bridge 一起装进
`%LOCALAPPDATA%\Vaultine\`，绿色版则两个 exe 并排放在解压目录里，都不需要再手动复制。
注册时优先取「与主程序同目录」的 bridge，找不到才退回安装目录——两种分发形态都能命中。

**能做什么**：

- 点扩展图标 → 看到当前站点匹配的条目（精确 / 子域分开标）→ 点「填充」→ 账号密码进入表单，
  焦点落在密码框，**不自动提交**。
- 页面上没有条目时 → 「保存此页面的账号」→ 读当前表单 → 桌面端弹确认框（放大显示域名、说明是
  新建还是更新）→ 用户确认后才写库。
- 保险库锁定时 → 点「唤出 Vaultine 解锁」，只会把窗口叫到前台，主密码永远在桌面端输入。

- **按站点自动填充**（默认关）：在弹窗底部打开「此站点自动填充」后，下次打开这个域名时账号密码会
  自动填进登录框。只填顶层页面、只在精确匹配的条目**恰好一条**时填、锁定时静默不填。

- **生成密码**：弹窗底部「生成密码」→ 在注册 / 改密页当场生成一个强密码，可复制或直接「填入本页」。
  生成由桌面端的 `BCryptGenRandom` 完成（和桌面端生成器是同一份实现），扩展不自己造随机数，也不缓存密码。
  锁定时同样可用——它不读保险库。只填空的密码框，不覆盖你已经输入的内容。

自动填充默认关闭是有意为之：密码一旦填进页面就在 DOM 里，页面自己的脚本能读到。手动填充把暴露窗口
限制在「点的那几秒」，自动填充会扩大到「打开这个站点之后」。所以由用户按站点逐个决定，而不是全局打开。
代价是扩展需要 `host_permissions`（可读取所有页面）——这是「页面加载时就知道该不该填」的必要条件，
`activeTab` 覆盖不了。开启后可在弹窗里随时关掉。

![扩展弹窗：条目与两个入口](docs/screenshots/extension-popup-main.png)

![扩展弹窗：生成密码](docs/screenshots/extension-generator.png)

**域名匹配用 Public Suffix List 算 eTLD+1**，不是字符串包含：`https://github.com.evil.com` 的
registrable domain 是 `evil.com`，匹配不到 `github.com` 的条目。`http` 页面允许填充（会标红提示
未加密），`file:` / `data:` / 扩展页一律不匹配。

**不做**：自动提交表单、Firefox、Passkey。

## 六、WebDAV 同步

左侧「同步」→ 填 WebDAV 目录地址、用户名、应用密码 → 保存并启用 → 点「立即同步」。
坚果云这类服务要单独生成**应用密码**，不要用登录密码。

![WebDAV 同步面板](docs/screenshots/sync-webdav.png)

**上传的就是磁盘上那个 `.vault` 文件的原始字节**：服务端拿到的和你本地完全一样，没有主密码就是一堆随机数据。
所以不需要信任服务端——它看到的只是密文。

每次同步按三样东西判断该做什么：本地文件指纹（版本号 + 整份文件 SHA-256）、远端指纹（ETag / 长度 /
修改时间）、上次同步记录。结论只有四种：

- 只有本地变了 → 上传
- 只有远端变了 → 下载（覆盖前把旧库写进 `history/`）
- 都没变 → 什么都不做
- 两边都变了，或者远端已有库但本地从没同步过 → **停下来让你选方向**，不自动覆盖

不做条目级合并是有意的：条目级归并遇到「本地删了、远端还在」会把删掉的密码复活，要判对就得给每条
记录墓碑和时钟。整份替换 + 让用户选一边，代价是多点一步，好处是不会静默丢条目。

**凭据**用 Windows DPAPI 加密存在 `%APPDATA%\io.vaultine.desktop\sync\sync.secret`，绑定当前用户；
换 Windows 账号或把配置拷到别的机器都解不开。密码不回传前端，界面只知道「有没有存过」。

`http://` 地址默认被拒，必须显式勾选「允许明文 HTTP」（内网自建 DAV 常见），界面同时标黄提示。
「断开」只删本机配置，**不会删远端文件**。

**不做**：定时自动同步、条目级合并、S3 / 对象存储、删除远端。

## 七、数据与安全模型

- 主密码从不落盘；`Argon2id(m=64MiB, t=3, p=4) + salt` 派生出 32 字节文件密钥。
- 文件 = 明文头（KDF 参数 / salt / revision）+ `ChaCha20-Poly1305` 密文；**头部整体作为 AAD**，
  改任意字段（含 revision）都会解密失败。
- 明文载荷只在本进程内存中存在，`Zeroizing` 在锁定时立即清零；条目的密码 / 备注 / TOTP 密钥在 drop 时
  由 `zeroize` 擦除，`Debug` 输出一律脱敏；列表接口只返回不含密码的 `EntryPreview`。
- 落盘是「写临时文件 → `sync_all` → 原子 `rename` 覆盖」，中途崩溃不会留下截断的保险库。
- 复制密码 / 验证码后 60 秒自动清空剪贴板。写入和清除都在 Rust 侧完成，清空前会读回剪贴板比对，
  只有仍是本次写入的值才清空——不会抹掉用户这期间复制的其他内容。
- 空闲 10 分钟自动锁定（锁定同时清剪贴板）。
- 托盘常驻：关闭窗口默认只是收进托盘，程序继续跑；托盘菜单可「显示窗口 / 锁定保险库 / 退出」。
  托盘里的锁定**先在 Rust 侧擦掉密钥**，再通知界面清屏——不等前端点头，因为渲染进程可能已经卡住。
  收进托盘**不会**自动锁定，离开座位请手动锁定；关掉这个开关后，关闭按钮就是直接退出。
- 主密码连续错误 3 次后指数退避（最长 30 秒），节流窗口内不跑 Argon2。
- 单实例运行：再次双击不会开第二个进程，而是把已开的窗口恢复并提到前台（避免两进程互相覆盖数据）。
  无边框窗口的 Win32 标题可能为空，所以找回窗口按进程映像名遍历顶层窗口，并用 `AllowSetForegroundWindow`
  保证真能切到前台。
- 密钥放在固定堆地址并 `VirtualLock`，防止被换页写入 pagefile。
- 保险库默认位置：`%APPDATA%\io.vaultine.desktop\vaults\personal.vault`；同目录 `history\` 里是最近 5 份
  历史版本（整份加密文件，回滚只需替换文件，不重新加密）。
- 更换主密码时**旧密码必校验**，锁定态与解锁态都一样：只有当前已经能用新密钥打开文件，才允许换。
  换完立即用新密钥整体重加密落盘，旧密码当场失效。
- 导出**默认不含密码与 TOTP**：CSV / JSON 都能导，含密码必须手动打开开关，打开即出现明文警告；
  导出后自动 `icacls /inheritance:r` 去掉从父目录继承的 `Everyone` 读权限（挡不住管理员，但挡住同机其他用户）。
- 导入只认 CSV，限 8MB / 20000 行、强制 UTF-8；表头里找不到标题与密码列直接拒绝，不做「猜着导入」；
  判重按「标题 + 账号」全等，导入永不覆盖既有条目。
- CSP 收紧到 `default-src 'self'`（另禁 `object-src` / `base-uri` / `frame-ancestors` / `form-action`），
  能力集只开 `core:default`、窗口控制与文件选择对话框（`dialog:allow-open` / `dialog:allow-save`），
  不开放文件系统与 shell 插件——读写导出文件的动作全部在 Rust 侧完成。
- WebDAV 同步**只上传密文**：上行是把磁盘上的 `.vault` 原始字节 PUT 出去，下行原样落盘，中间不解密，
  因此服务端不可信也不影响机密性。同步凭据用 Windows DPAPI 加密存本机 `sync\sync.secret`（绑定当前用户），
  不写进 `sync.json`，也不回传前端。
- 下载覆盖本地库前先把旧文件整份写进 `history\`；远端内容不是合法保险库（头部校验失败）直接拒绝，
  本地文件字节不变。
- Windows Hello 解锁（默认关闭）：开启时先用主密码校验身份，再用系统对话框（**绑定本窗口的 HWND**）
  做一次验证，然后把**文件密钥**用 DPAPI 加密存 `hello.secret`（绑定当前 Windows 用户 + `icacls` 收权限）。
  解锁时先验人、再解材料；材料里记着建立时的 `salt` 与库路径，改主密码 / 换库文件都会让它失效
  （返回 `stale`，提示用主密码解锁后重新开启）。**不重新跑 Argon2**，KDF 参数一点没降。
  **它只是主密码的辅助登录方式**：没有保险库文件时锁屏不出现 Hello 按钮，后端 `hello_enable` / `hello_unlock`
  也直接回 `no_vault`（连系统对话框都不弹）——创建保险库、换设备重建密钥、恢复历史版本，都只能走主密码。
  边界：DPAPI 绑定的是 Windows 账户，不是这次登录会话，同账户进程可绕过 Hello 直接解密——所以它是
  「离座防护」，不是「抗恶意软件」。

![锁屏：使用 Windows Hello 解锁](docs/screenshots/hello-lockscreen.png)

![安全设置：Windows Hello 快速解锁](docs/screenshots/hello-settings.png)

防什么、不防什么写得很直白，见 [安全审计记录](docs/04-安全审计.md) 第五节；那里也列了仅剩的两项遗留
（exe 未数字签名、管理员权限进程可读库文件）与理由。

## 八、已知限制（0.1.0）

1. 同步只支持 WebDAV 且只有手动触发：没有定时自动同步，也没有条目级合并（冲突只能在两边里选一边）。S3 / 对象存储仍是占位。
2. Windows Hello 已接入但默认关闭：需先解锁，再在「安全设置 → Windows Hello 快速解锁」里输入主密码开启。
   **它只辅助登录，不能创建保险库**：没有库文件时锁屏不显示按钮，后端也会拒绝（`no_vault`）。它挡的是
   「别人坐到这台电脑前」，**挡不住**同账户下的恶意软件（后者可以直接调 `CryptUnprotectData` 解开
   `hello.secret`）；设备丢失且 Windows 账户本身是弱口令时风险会上升。改主密码后材料自动失效，需要重新开启。
3. 导入只支持 CSV；KeePass `.kdbx` 未实现（要解析 KDBX 4 容器与 AES/Argon2-KDF，属二期）。
   导出的 JSON 是本程序的私有结构，方便迁移，不是通用标准。
4. 历史版本只保留最近 5 份且只在本机；回滚前没有"预览某版本内容"的能力，只能按版本号与时间判断。
5. 浏览器 `npm run dev` 下为内存 mock（标题栏显示「演示模式」），数据不落盘。
6. 当前构建基于 GNU 工具链（`x86_64-pc-windows-gnu`）。NSIS 安装包（0.1.0，currentUser 模式）
   已实测静默安装与卸载；`Program Files` 的 perMachine 模式未打包验证。
7. 解锁后的增删改查、TOTP 秒级刷新等交互只做了逻辑与单测验证，尚未在真机上完整人工点测。
   单实例唤起和剪贴板到期清除已单独实测通过；改主密码、历史回滚、导入导出、关闭收进托盘
   已用 CDP 与 Win32 消息在 debug 构建上实测通过。
8. 托盘图标的左键单击与右键菜单点击无法在无头环境里模拟，需要人工点一次确认；
   菜单项绑定的代码路径（`show_main` / `lock_from_tray`）已审读，但没有自动化实测覆盖。
9. 窗口收进托盘后 WebView2 会节流后台定时器，「空闲 10 分钟自动锁定」可能被推迟。
10. 插件包只提供「加载已解压的扩展程序」这一种装法：未上架商店、也没有签名证书，所以没有 `.crx`。
    native host 注册可以在设置页点完成，但仍需用户手动做一次——扩展 ID 只有浏览器加载之后才存在，
    安装器无从预知，这一步没法自动化。
11. 卸载不会清掉 native host 的注册表项与 manifest（安装器只认自己装的文件）。残留一条指向已删
    manifest 的记录不会报错，浏览器只是调不起 host；需要时在设置页点「撤销注册」再卸载。
   空闲计时仍在渲染进程里，没挪到 Rust 侧；离开座位请手动锁定或用托盘的「锁定保险库」。
10. 无边框窗口目前是直角，未做 Windows 11 圆角。
11. 浏览器扩展**的自动填充没有在真实浏览器里跑过**：手动填充与桥已端到端实测；自动填充只能人工验证——Chrome 137 起移除了 `--load-extension` 命令行开关，
    无头自动化加载未打包扩展不可行，需要人工在 `chrome://extensions` 里加载 `extension\` 目录。
    桌面端侧的桥与匹配逻辑已用 `scripts/bridge-selftest.mjs` 全链路实测（见构建记录第十二节），
    但「填充进真实表单」「填充后 DevTools 里有没有密码残留」这两项还缺人工验证。
12. 扩展 ID 未固定（未写 `manifest.key`）。重新加载目录后 ID 可能变化，要回设置页把新 ID 填进去
    重新注册，否则扩展会报「连不上桌面端」。三个浏览器各自装在不同路径时 ID 各不相同，
    这时要分别填三行（manifest 最多放行三个 ID，正好一个浏览器一个）。
13. 按站点开启自动填充后，该站点一旦被 XSS 或第三方脚本污染，密码填进页面的那一刻就能被读到——这是自动填充本身的代价，不是实现缺陷。缓解手段是「默认关 + 按站点开 + 只填顶层 + 精确唯一才填」。
    同时 host_permissions 让扩展具备读取所有页面 DOM 的权限，chrome://extensions 里会显示「读取和更改您在所访问网站上的所有数据」。
14. 同步服务端要支持 `PROPFIND`（depth 0）、`GET`、`PUT`、`MKCOL` 这四个方法。只给文件浏览、不给写权限的
    网盘无法使用；返回里既无 `ETag` 也无 `Last-Modified` 的服务端会让每次同步都按「远端变了」处理，
    表现为频繁触发下载确认——功能可用，但体验差。
15. 同步凭据用 DPAPI 绑定当前 Windows 用户，换机器或换账号后要重新填一次应用密码；
    `sync.json` 里的地址与远端文件名会随之迁移，密码不会。
16. 同步没有后台任务：只在点「立即同步」时联网，关掉应用就不会同步。
17. 扩展的「生成密码 → 填入本页」没有在真实注册页验证过：协议链路与弹窗布局已实测，
    但真实表单的怪癖（多步骤注册、iframe 内的表单、框架对 `input` 事件的额外校验）只能在真机撞。

## 九、界面

无边框窗口，标题栏只有一层：品牌名 / 状态徽标 / 自绘的最小化、最大化、关闭。

![桌面端主界面与新建条目面板](docs/screenshots/window-newentry-desktop.png)

窄屏（≤860px）自动切成移动布局：列表占满，详情面板从右侧滑入，底部是标签栏。

![窄屏详情面板](docs/screenshots/window-newentry-mobile.png)

顶栏齿轮打开「安全设置」：上半是更换主密码（旧密码必校验，带强度提示），中间是历史版本回滚，
底部是「关闭窗口时收进托盘」的开关。

![安全设置 · 更换主密码](docs/screenshots/settings-change-password.png)

![安全设置 · 历史版本](docs/screenshots/settings-history.png)

![安全设置 · 窗口行为](docs/screenshots/settings-window-prefs.png)

顶栏的方形箭头图标打开「导入 / 导出」：格式分段按钮 + 「包含密码」开关，打开开关才写明文。

![导入 / 导出 · 默认不含密码](docs/screenshots/portability-panel.png)

![导入 / 导出 · 含密码时的明示警告](docs/screenshots/portability-secret.png)

左侧「同步」是 WebDAV 配置面板（未配置时的表单态；已配置后的状态视图见第六节）。

![WebDAV 同步 · 配置表单](docs/screenshots/sync-webdav-form.png)

`docs/screenshots/` 下另有 `window-frameless.png`（解锁页）与 `web-*` 三档浏览器基准图。
`desktop-running*.png` 是改无边框之前的旧界面，仅作历史对照。

## 十、相关文档

- [架构设计](docs/01-架构设计.md) — 三层划分、状态机、命令清单
- [Vault 文件格式规范](docs/02-Vault文件格式规范.md) — `VLTN` 头、密文布局、版本演进
- [构建与验证记录（0.1.0）](docs/03-构建与验证记录.md) — 命令、踩坑、每次加固的实测记录
- [全量测试与打包验证（0.1.0）](docs/20261206-Vaultine-0.1.0-全量测试与打包验证.md) — 单测、NSIS 安装包安装/卸载实测、资产哈希
- [浏览器插件方案与实现](docs/20261206-浏览器插件方案.md) — 为什么不走 HTTP、PSL 匹配、保存确认流程、实测记录
- [WebDAV 同步方案](docs/20261206-WebDAV同步方案.md) — 同步决策矩阵、为什么不合并、ETag 坑、安全边界、26 项实测清单
- [安全审计记录（0.1.0）](docs/04-安全审计.md) — 16 项修复、威胁模型边界、依赖扫描结论