# AGENTS.md — Vaultine 项目工作约束

> 适用对象：任何进入本仓库的 Agent。开始工作前先读完本文件；涉及发版、远端写、构建目录时，再读工作区根 `AGENTS.md` 与 `00-规范\` 下对应规则。本文件是项目级约束，不替代全局规则；两者冲突时按更严格的一条执行。

> 当前执行口径是 [`docs/20261213-Vaultine-双分支状态与开发路线图.md`](docs/20261213-Vaultine-双分支状态与开发路线图.md)。`docs/20261211-*` 的旧计划只作历史参考，不要按旧进度直接开工。

## 一、项目与分支

Vaultine 是本地优先密码管理器：保险库是一个加密 `.vault` 文件，不注册账号、不上传明文、不依赖托管服务。Windows 端是 Tauri 2 + React + Rust；鸿蒙 PC 端是 ArkTS `UIAbility` + ArkWeb + 同一套 React，Rust 核心尚未接入。

| 分支 | 定位 | 当前基线 |
|---|---|---|
| `main` | Windows 正式发布分支 | `0.6.0`（Git 仓库同步，本地已打包待推送/发布）；HEAD 以 `git log` 为准，最近发布 tag 为 `v0.5.1` → `7815d51` |
| `feature/harmonyos-pc` | 鸿蒙 PC（2in1）独立演进分支 | 已推送到 `origin/feature/harmonyos-pc`；HEAD 以 `git log` 为准 |

硬约束：

- 不在 `main` 上直接做鸿蒙工程改动；不在鸿蒙分支重构 `src-tauri` 的 Windows 专有实现。
- 鸿蒙分支只放 `harmonyos/`、跨平台 crate 兼容改动、鸿蒙验证文档与截图；`.vault` 格式与安全语义必须与 `main` 保持一致。
- 跨平台 crate 改动必须同时通过 Windows 全量测试，不能只看鸿蒙构建。
- 默认远端只保留 `main` + `dev`；`feature/harmonyos-pc` 是用户明确要求的例外，保留远端。不要新推其他 `feature/*`。
- push、tag、建删远端分支、覆盖远端必须有用户当轮显式指令；禁止自动推送。GitCode HTTPS 令牌流程按 `00-规范\GIT_PUSH_RULES.md`，令牌零落盘；本仓库 `origin` 实际是 SSH。
- 合并门槛：P1/P2 通过，且 Windows 0.6.0 全量测试不回归，才评估合并。合并前 `main` 始终是 Windows 发布基线。

## 二、先读什么

按任务选读，不要只凭记忆改代码：

1. 双分支状态与路线图：`docs/20261213-Vaultine-双分支状态与开发路线图.md`
2. 架构与边界：`docs/01-架构设计.md`
3. 保险库格式：`docs/02-Vault文件格式规范.md`
4. 安全模型：`docs/04-安全审计.md`
5. 构建、测试与打包：`docs/05-开发与构建.md`、`scripts/preflight.ps1`、`scripts/pack.ps1`
6. 鸿蒙工程：`harmonyos/README.md`、`docs/20261212-Vaultine-鸿蒙PC适配调研与打包方案.md`
7. 鸿蒙最近验证：`docs/20261212-Vaultine-鸿蒙PC-P2验证记录.md`、`P3验证记录.md`、`P4验证记录.md`

注意：`docs/05-开发与构建.md` 里仍有旧测试数量和旧扩展版本号，架构与命令可用，具体状态以代码、`preflight.ps1` 输出和最新路线图为准。

## 三、常用命令

Windows（仓库根）：

```powershell
npm install
npm run dev                 # 纯浏览器演示，内存数据
npm run tauri:dev           # Tauri 桌面联调
npm run build               # tsc --noEmit + vite build
pwsh -File scripts\preflight.ps1   # 发版门禁：版本、构建、150 项单测、审计
pwsh -File scripts\pack.ps1         # 产出 release 资产
```

鸿蒙（仓库根，仅 `feature/harmonyos-pc`）：

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-harmonyos.ps1
```

该脚本会先做 `tsc --noEmit`，再用 `vite.config.harmonyos.ts` 输出单文件 IIFE 到 `harmonyos/entry/src/main/resources/rawfile/web`，最后调用 DevEco 自带 `hvigorw` 构建 debug HAP，产物复制到 `build-debug/harmonyos/` 并打印 SHA-256。

构建目录按用途分开，不要混用：

- `build-debug/`：日常开发编译
- `build-test/`：发版前全量测试
- `build/`：正式版编译 / 打包
- `release/`：正式发包唯一出口；只由 `build` 产物生成

## 四、代码与安全边界

- 保险库明文只允许出现在 Rust 进程内存；ArkTS / React / 浏览器扩展不得持有主密码或文件密钥。
- `.vault` 的 KDF 参数、`ChaCha20-Poly1305`、头部 AAD、版本兼容不能削弱；改格式必须同步 `docs/02-Vault文件格式规范.md`，并保留 v1/v2 读取兼容。
- 不把主密码、条目密码、TOTP 密钥、WebDAV 凭据写入日志、截图、错误信息或测试夹具。
- 不在生产包中混入 mock 认证、演示密钥或“跳过解锁”开关；模拟器的 HUKS 不可用必须如实显示“不可用”，不能伪造成功。
- 鸿蒙 JSBridge 使用同步方法 + 最后一个 callback 回传 JSON；不要把 ArkTS `Promise` 直接交给 ArkWeb 异步桥，实测会只拿到 `0`。
- ArkWeb 以 `file://` 加载 `$rawfile` 时不能直接用 ES module；必须走单文件 IIFE，HTML 入口不要带 `type="module"`。
- P4 浏览器桥的宿主代码保留，但当前模拟器浏览器缺 `ohos.permission.WEB_NATIVE_MESSAGING`，不要改浏览器 HAP 补权限、不要用 `atm perm -g` 给 release token 补授，也不要伪造 `connectNative` 成功。
- 浏览器扩展的 Windows 路径逻辑不要因鸿蒙分支改动而回归；改 `extension/bridge.js` 后至少跑 Node 路由单测和 Windows 扩展回归。

## 五、文档与交付

- `README.md` 是对外发布文档，只写安装、使用、安全边界与限制；开发构建、阶段计划、验证日志放 `docs/`。
- 新文档用 `docs/YYYYMMDD-主题.md`；截图放 `docs/screenshots/<阶段>/`，文件名用短横线语义名，不要用 agent id / session id。
- 每个鸿蒙阶段结束必须留下：验证记录、截图、HAP 字节数与 SHA-256、当前限制；模拟器结论必须标注“模拟器”，不能写成真机通过。
- Windows 发版按 `00-规范\RELEASE_QUALITY_RULES.md`、`README_SYNC_RULES.md`、`BUILD_DIR_RULES.md` 执行；README 改动与代码同批提交。
- 新项目文件按 `00-规范\FILE_PLACEMENT_RULES.md` 归类；不确定先放 `01-Inbox\`，不要落在工作区根。

## 六、当前优先级

- `main`：0.6.0（Git 仓库同步）本地已打包，待推送与发布；后续功能按路线图排序，原 0.6.0 计划的 KeePass `.kdbx` 导入顺延到下一版本。
- `feature/harmonyos-pc`：最高优先级是 P1，把 `vault_core` / `vault_crypto` 交叉编译为 OHOS `.so` 并通过 ohos-rs/NAPI 接入；在完成前，HAP 仍是演示模式。
- P3 真机语义、P5 签名 APP 可以与 P1 并行准备；P4 等浏览器 `5.1.10.300+` 或真实设备再复测；P6/P7 放在核心稳定之后。

## 七、Agent 提交署名（v1.3.0 统一身份）

自 2026-12-14 起，本仓库所有由 Agent 产生或代提交的 `git commit`（含 `amend`、`cherry-pick`、`rebase`、`merge` 生成的新提交）必须遵守 `00-规范\AGENT_COMMIT_SIGNATURE_RULES.md` **v1.3.0**：

- `author` 与 `committer` 必须完全相同，统一为 `AZE-BlackCore <embeddedhw-lab@foxmail.com>`。
- 身份中不得出现 Agent 应用名、模型名、厂商名（如 `Doubao (...)`），也不得混入会话 ID、时间戳等易变信息。
- 提交正文末尾只保留一条 `Signed-off-by: AZE-BlackCore <embeddedhw-lab@foxmail.com>`，由 `git commit -s` 自动生成。
- 直接使用仓库/全局 `user.name` / `user.email`；身份不符时用 `git -c` 在本次命令内临时对齐，禁止改写 `.git/config` 或全局配置。
- v1.2.0 的三方署名与 `GIT_AUTHOR_*` / `GIT_COMMITTER_*` 分流写法已废止；新提交不再按应用名 / 模型名区分 Agent。
- 本规则不追溯 v1.1.0 / v1.2.0 存量提交；已推送历史不得擅自重写，除非用户本轮明确要求。

标准提交模板：

```powershell
$n = (git config --get user.name).Trim()
$e = (git config --get user.email).Trim()
if ($n -ne 'AZE-BlackCore' -or $e -ne 'embeddedhw-lab@foxmail.com') {
    throw "身份不符：$n <$e>；先用 git -c 临时对齐。"
}

git commit -s -m '<type>(<scope>): <subject>'
```

提交后必须核对：

```powershell
git log -1 --format='A: %an <%ae>%nC: %cn <%ce>%nB'
```

合格标准：`A:` 与 `C:` 完全相同，均为 `AZE-BlackCore <embeddedhw-lab@foxmail.com>`；正文只有一条 `Signed-off-by: AZE-BlackCore <embeddedhw-lab@foxmail.com>`；`git config --get user.name` / `user.email` 未被改动。

## 八、完成定义

Windows 功能：

- `npm run build` 通过；相关 Rust 单测通过；涉及发版时 `preflight.ps1` 全绿。
- 受影响的行为有实测记录；CHANGELOG、README（如对外行为变化）同步更新。
- 不引入明文密钥、不降低 KDF、不破坏 `.vault` 兼容。

鸿蒙阶段：

- `build-harmonyos.ps1` 成功，记录 HAP 字节数与 SHA-256。
- 更新 `harmonyos/README.md` 与对应 `docs/20261212-...-P<n>验证记录.md`。
- 截图能证明当前状态；不能证明的部分写成“未验证/受环境阻塞”，不要写成“通过”。
- 若改宿主或扩展，说明是否重建 HAP、是否覆盖到设备、是否需要真机复测。
