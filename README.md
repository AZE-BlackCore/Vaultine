# Vaultine · 本地优先的密码管理器

> 版本 **0.1.0**（开发中）｜ 单元编号 `02-PersonalProjects/02-AppProjects/23-Vaultine`
> 技术栈：Tauri 2 + Rust（Argon2id / ChaCha20-Poly1305）+ React 18 + TypeScript + Vite

Vaultine 是一款**本地优先**的 Windows 桌面密码管理器：主数据源是磁盘上的单个加密 `.vault` 文件，
不注册账号、不依赖云端；同步是未来的可选插件，且只上传加密后的文件本体。

## 一、现在能做什么

| 能力 | 说明 |
|---|---|
| 建库 / 解锁 / 锁定 | 主密码派生文件密钥，解锁后明文只在本进程内存里；空闲 10 分钟自动锁 |
| 条目管理 | 标题、账号、密码、网址、备注、标签、收藏，支持新建 / 编辑 / 删除 |
| TOTP | 内置 RFC 6238 计算，验证码按 30 秒刷新，不依赖外部库 |
| 密码生成器 | 长度与字符集可选，随机源来自 Rust 侧 CSPRNG |
| 健康检查 | 统计弱密码、重复密码、长期未改、缺 TOTP 的条目 |
| 桌面交互 | 无边框窗口、自绘标题栏、列表 / 详情双栏；≤860px 自动切移动布局 |
| 纯浏览器演示 | `npm run dev` 下不依赖 Rust，用内存 mock 走通全部界面（标注「演示模式」） |

数据位置：`%APPDATA%\io.vaultine.desktop\vaults\personal.vault`（同目录有 `.bak` 快照）。
**备份就是复制这个文件**；它是自包含的，头部带 KDF 参数与 salt，换机器只要记得主密码。

## 二、当前完成度

| 模块 | 状态 |
|---|---|
| `crates/vault_crypto`（Argon2id 派生 + ChaCha20-Poly1305 AEAD + 内存零化） | ✅ 已实现，6 个单测 |
| `crates/vault_core`（.vault 格式、条目 CRUD、快照、健康检查、TOTP） | ✅ 已实现，20 个单测 |
| Tauri IPC 命令层（14 个命令） | ✅ 已实现 |
| React 前端（解锁 / 列表 / 详情 / 编辑 / 健康 / 同步 / 生成器） | ✅ 已实现，桌面与移动布局 |
| 本机构建（debug + release）与 26 个单测 | ✅ 全绿，见 [构建与验证记录](docs/03-构建与验证记录.md) |
| 发版门禁 `scripts/preflight.ps1` | ✅ 一条命令跑完七项检查 |
| 云端同步（WebDAV / S3）、Windows Hello、浏览器扩展 | ⏳ 二期，界面已占位 |

## 三、目录结构

```text
23-Vaultine/
├── src/                     # React 前端（Vite）
│   ├── components/          # LockScreen / Sidebar / DetailPanel / HealthView / WindowControls …
│   ├── api.ts               # IPC 封装（浏览器下退化为内存 mock）
│   ├── format.ts            # 时间格式化、强度展示、剪贴板封装
│   ├── styles.css           # 设计样式（含 860px 移动端断点）
│   └── App.tsx              # 状态编排
├── src-tauri/               # Tauri 应用与 IPC 命令
│   ├── src/lib.rs           # 13 个业务命令 + 注册 clipboard::copy_secret
│   ├── src/single_instance.rs  # 命名互斥体单实例 + 窗口唤起
│   ├── src/clipboard.rs     # 敏感文本剪贴板（写入 / 比对 / 到期清除）
│   └── tauri.conf.json      # 窗口、CSP、打包配置
├── crates/
│   ├── vault_crypto/        # 纯密码学，无 IO
│   └── vault_core/          # 保险库格式与业务模型，不依赖 Tauri
├── scripts/
│   ├── preflight.ps1        # 发版前门禁（含依赖漏洞扫描与打包）
│   ├── cdp-eval.mjs         # 对运行中的 WebView2 执行 JS（调试 IPC / 布局）
│   └── cdp-shot.mjs         # 通过 CDP 截图（须旧版 --headless + --force-device-scale-factor=1）
├── docs/                    # 架构、格式规范、构建记录、安全审计、截图
├── build-debug/             # 开发编译（CARGO_TARGET_DIR）
├── build-test/              # 发版前全量测试
├── build/                   # 正式版编译 / 打包
└── release/                 # 正式发包目录（含 history/）
```

## 四、开发与构建

前端：

```powershell
npm install
npm run dev          # 纯浏览器调试，内存 mock，数据不落盘
npm run tauri:dev    # 桌面端联调（Vite 热更新 + Tauri 窗口）
npm run build        # tsc --noEmit + vite build
```

Rust 侧。本机 PATH 里没有 `cargo` / `node`，且需要 MinGW 的链接器，必须显式指定：

```powershell
$root='E:\AZE-BlackCore-Agent\02-PersonalProjects\02-AppProjects\23-Vaultine'
$env:PATH="E:\AZE-BlackCore-Agent\16-Tools\xpack-tools\xpack-mingw-w64-gcc-15.2.0-2\bin;$env:PATH"
$env:CARGO_HOME='C:\Software\rust\cargo'; $env:RUSTUP_HOME='C:\Software\rust\rustup'
$cargo='C:\Software\rust\cargo\bin\cargo.exe'

# 日常单测（进 build-debug，图快）
$env:CARGO_TARGET_DIR="$root\build-debug\target"; & $cargo test -p vault_crypto -p vault_core
# 发版前全量单测（进 build-test，不复用开发增量产物）
$env:CARGO_TARGET_DIR="$root\build-test\target";  & $cargo test -p vault_crypto -p vault_core
# 正式版编译（进 build）
$env:CARGO_TARGET_DIR="$root\build\target";       & $cargo build -p vaultine --release
```

构建目录按 `00-规范/BUILD_DIR_RULES.md`：`build-debug` 开发自测、`build-test` 发版前全量测试、
`build` 出正式产物、`release` 是唯一发包出口。**当前阶段不推送远端。**

### 发版：一条命令

```powershell
pwsh -File scripts\preflight.ps1          # 只检查
pwsh -File scripts\preflight.ps1 -Pack    # 检查通过后打便携包、重写 release\SHA256SUMS.txt
```

依次做七件事：①三处版本号一致性 ②`tsc --noEmit` + `vite build` ③`build-test` 下全量单测
④`build` 下 release 编译并断言零告警 ⑤`cargo audit` + `npm audit` ⑥签名状态检查 ⑦可选打包。

依赖扫描有三个坑已经踩过并写进脚本：`cargo-audit` 要在 workspace 根跑（`Cargo.lock` 在那儿，
在 `src-tauri` 里跑报 `Couldn't load Cargo.lock`）；它的 `--json` 必须重定向到文件再解析
（stderr 上的进度信息一合并就把 JSON 弄坏）；`npm audit` 必须显式加 `--registry=https://registry.npmjs.org`
（npmmirror 不实现该接口会返回 404）。拉不到 advisory-db 时脚本退到本地缓存并明确告警，不会静默跳过。

### 本机构建踩坑记录（Windows + GNU 工具链）

1. **工具链版本**：本机默认 `1.87.0-x86_64-pc-windows-gnu` 低于 `tauri-utils 2.11` 要求的 1.92，
   项目根 `rust-toolchain.toml` 已固定 `channel = "stable"`（实测 1.100.1），只对本项目生效。
2. **crate-type 只用 rlib**：`src-tauri/Cargo.toml` 中 `crate-type = ["rlib"]`。mingw 链接 cdylib 会报
   `export ordinal too large`，桌面端不需要 staticlib/cdylib（那是移动端用的）。
3. **必须启用 custom-protocol**：`default = ["custom-protocol"]`，否则 exe 会去连 `localhost` 开发服务器，
   界面显示「拒绝连接」。
4. **CSP 与内联样式**：`tauri.conf.json` 的 `style-src` 需保留 `'unsafe-inline'`，Vite 注入的样式才能生效。
5. **不要在 setup 里运行时改窗口尺寸**：200% DPI 下会被压成 3×3，尺寸一律交给 `tauri.conf.json`。

## 五、数据与安全模型

- 主密码从不落盘；`Argon2id(m=64MiB, t=3, p=4) + salt` 派生出 32 字节文件密钥。
- 文件 = 明文头（KDF 参数 / salt / revision）+ `ChaCha20-Poly1305` 密文；**头部整体作为 AAD**，
  改任意字段（含 revision）都会解密失败。
- 明文载荷只在本进程内存中存在，`Zeroizing` 在锁定时立即清零；条目的密码 / 备注 / TOTP 密钥在 drop 时
  由 `zeroize` 擦除，`Debug` 输出一律脱敏；列表接口只返回不含密码的 `EntryPreview`。
- 落盘是「写临时文件 → `sync_all` → 原子 `rename` 覆盖」，中途崩溃不会留下截断的保险库。
- 复制密码 / 验证码后 60 秒自动清空剪贴板。写入和清除都在 Rust 侧完成，清空前会读回剪贴板比对，
  只有仍是本次写入的值才清空——不会抹掉用户这期间复制的其他内容。
- 空闲 10 分钟自动锁定（锁定同时清剪贴板）。
- 主密码连续错误 3 次后指数退避（最长 30 秒），节流窗口内不跑 Argon2。
- 单实例运行：再次双击不会开第二个进程，而是把已开的窗口恢复并提到前台（避免两进程互相覆盖数据）。
  无边框窗口的 Win32 标题可能为空，所以找回窗口按进程映像名遍历顶层窗口，并用 `AllowSetForegroundWindow`
  保证真能切到前台。
- 密钥放在固定堆地址并 `VirtualLock`，防止被换页写入 pagefile。
- 保险库默认位置：`%APPDATA%\io.vaultine.desktop\vaults\personal.vault`。
- CSP 收紧到 `default-src 'self'`（另禁 `object-src` / `base-uri` / `frame-ancestors` / `form-action`），
  能力集只开 `core:default`，不开放文件系统与 shell 插件。

防什么、不防什么写得很直白，见 [安全审计记录](docs/04-安全审计.md) 第五节；那里也列了仅剩的两项遗留
（exe 未数字签名、管理员权限进程可读库文件）与理由。

## 六、已知限制（0.1.0）

1. 云端同步（WebDAV / S3）仅界面占位，未实现传输与冲突合并。
2. Windows Hello / Touch ID 未接入，解锁按钮为禁用态。
3. 导入 KeePass `.kdbx`、导出功能未实现。
4. 浏览器 `npm run dev` 下为内存 mock（标题栏显示「演示模式」），数据不落盘。
5. 本机 Rust 为 GNU 工具链：桌面 exe（debug / release）已实测可启动，NSIS 安装包尚未实测。
6. 解锁后的增删改查、TOTP 秒级刷新等交互只做了逻辑与单测验证，尚未在真机上完整人工点测。
   单实例唤起和剪贴板到期清除已单独实测通过。
7. 无边框窗口目前是直角，未做 Windows 11 圆角。

## 七、界面

无边框窗口，标题栏只有一层：品牌名 / 状态徽标 / 自绘的最小化、最大化、关闭。

![桌面端主界面与新建条目面板](docs/screenshots/window-newentry-desktop.png)

窄屏（≤860px）自动切成移动布局：列表占满，详情面板从右侧滑入，底部是标签栏。

![窄屏详情面板](docs/screenshots/window-newentry-mobile.png)

`docs/screenshots/` 下另有 `window-frameless.png`（解锁页）与 `web-*` 三档浏览器基准图。
`desktop-running*.png` 是改无边框之前的旧界面，仅作历史对照。

## 八、相关文档

- [架构设计](docs/01-架构设计.md) — 三层划分、状态机、命令清单
- [Vault 文件格式规范](docs/02-Vault文件格式规范.md) — `VLTN` 头、密文布局、版本演进
- [构建与验证记录（0.1.0）](docs/03-构建与验证记录.md) — 命令、踩坑、每次加固的实测记录
- [安全审计记录（0.1.0）](docs/04-安全审计.md) — 14 项修复、威胁模型边界、依赖扫描结论