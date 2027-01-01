# Git 同步：GitHub 支持与仓库文档（0.7.0）

> 日期：2027-01-01
> 分支：`feat/git-sync-github-repo-docs`（从 `dev` 的 `137ab03` 拉出）
> 范围：在 0.6.0 的 Git 仓库同步（[`20270101-Git仓库同步方案.md`](20270101-Git仓库同步方案.md)）之上，新增 GitHub 私有仓库支持；手动同步（上传 / 恢复旧版）时在仓库根目录写入脱敏后的 `README.md` 与 `CHANGELOG.md`（更新记录）。不改保险库格式、加密参数、WebDAV 同步语义与「只传密文」的边界。

## 1. GitHub 仓库支持

### 1.1 平台识别

`vault_sync::GitProvider::from_url`（`crates/vault_sync/src/git.rs`）只看仓库地址的主机名，大小写不敏感：

| 仓库地址主机名 | 平台 | Basic 认证用户名 | 令牌说明 |
|---|---|---|---|
| `github.com`、`*.github.com` | `GitHub` | `x-access-token` | Personal Access Token（经典或细粒度），需仓库读写权限 |
| 其他（含 `gitcode.com` 与自建 GitLab） | `GitCode` | `oauth2` | GitCode 访问令牌 / GitLab 系令牌 |

- 认证头仍是 `-c http.extraHeader=AUTHORIZATION: Basic base64("<user>:<token>")`，只在调用 `git` 联网时临时注入；令牌走 Windows DPAPI（`sync/git.secret`），不写 `.git/config`、不拼进 URL、不回传界面。
- 仓库地址校验口径不变：只接受不带用户名 / 令牌的 `https://` 地址。
- 报错映射补充 GitHub 常见信息：`Bad credentials`、`Support for password authentication was removed` 同样归入「认证失败」，提示里带上平台名。
- 状态接口 `git_sync_status` 新增 `provider`（`github` / `gitcode`），界面用它显示徽章，并在配置表单里按平台切换令牌占位提示。

### 1.2 改动点

| 文件 | 改动 |
|---|---|
| `crates/vault_sync/src/git.rs` | 新增 `GitProvider`（`from_url / slug / label / username / auth_header`）；`Git` 记录并使用 provider 生成认证头；报错映射补 GitHub 文案；新增 `commit_and_push_with_files`（多文件同一提交） |
| `crates/vault_sync/src/repo_docs.rs` | 新增：README.md / CHANGELOG.md 渲染与脱敏 |
| `crates/vault_sync/src/lib.rs` | 导出 `repo_docs` 与 `GitProvider` |
| `src-tauri/src/git_sync.rs` | 手动上传 / 恢复时生成文档并与 `.vault` 同一提交；状态新增 `provider` |
| `src/types.ts`、`src/components/GitSyncView.tsx`、`src/components/SyncView.tsx` | 平台徽章、占位提示、页签标题与说明文案 |

## 2. 仓库文档与提交语义

手动同步（`GitAction::Upload`）与「恢复旧版」（`git_sync_restore`）都会：

1. 用本次要写入的 `.vault` 字节读出头部（版本号 `revision`、设备标识 `device_id`）作为「本次」记录（提交哈希在提交前无法得知，记作「本次提交」）；
2. 读取远端分支上改过 `.vault` 的历史提交（最多 19 条，合计 20 条），逐条从该提交的 `.vault` 头部取版本号与设备标识、从提交时间取 UTC 时间、从提交说明归类动作（`vault: restore <短哈希>` → 恢复旧版本；其余 → 上传更新）；
3. 渲染仓库根目录的 `README.md` 与 `CHANGELOG.md`；
4. 通过 `Git::commit_and_push_with_files` 把 `.vault`、`README.md`、`CHANGELOG.md` 放进**同一个提交**再推送。

约束：

- `.vault` 没有变化时不提交（不会留下只改文档的空提交）；
- `git log` 版本历史仍只列改过 `.vault` 的提交，文档随密文同批更新，不额外增加版本；
- 额外文件路径同样过 `validate_remote_path`（不能是 `.git`、不能跳出仓库、不能与保险库路径相同）；
- 下载方向不写文档（只读）。

`README.md` 内容：仓库内文件说明表、当前状态（版本号 / 最近操作 / UTC 时间 / 掩码设备标识 / 大小 / 分支）、安全说明（只含密文、令牌不进仓库、已脱敏）、恢复步骤。`CHANGELOG.md` 内容：每条记录含 `## <UTC 时间> · 第 N 版` 与动作、提交（短哈希或「本次提交」）、设备（掩码）、大小。

## 3. 脱敏规则

文档会长期留在仓库提交历史里，因此只写受控字段、默认脱敏（实现见 `repo_docs.rs`，单测覆盖）：

| 数据 | 处理 |
|---|---|
| 设备标识（UUID） | 只保留前 4 位字母数字 + `****`（如 `3f2a****`）；过滤后不足 6 位写「已隐藏」。文档与新建提交的提交说明（`vault: update rev N · 3f2a****`）都只写掩码 |
| 旧提交说明 | 不搬运原文，只用前缀归类为受控动作标签（上传更新 / 恢复旧版本），避免旧说明里的完整设备标识进入文档 |
| 恢复来源哈希 | 只保留十六进制字符并截到 7 位，不合法时只写「恢复旧版本」 |
| 本机路径 / Windows 用户名 / 主机名 / 邮箱 / 令牌 / 仓库地址凭据 | 一律不写入；文档中只出现仓库内相对路径与分支名 |
| 时间 | 一律 UTC（`YYYY-MM-DD HH:MM UTC`），不暴露本机时区 |
| 分支名 / 路径等文本 | 去控制字符、反引号替换为单引号、Markdown 表格竖线转义、超长截断 |

`README.md` 与 `CHANGELOG.md` 每次手动同步整体覆盖，建议不要在仓库里手工修改这两个文件。

## 4. 验证

- `cargo test -p vault_sync`：38 项通过。新增 `repo_docs` 6 项（掩码、UTC 换算含闰日 2024-02-29、短哈希过滤、README 脱敏、更新记录排序与注入过滤、空记录与表格转义）；`git` 新增 `provider_detection_and_auth_headers`；`local_bare_repo_roundtrip` 增加：带 README.md / CHANGELOG.md 的提交与 `.vault` 同树、版本历史只多 1 条、密文未变不产生提交、文档路径写 `.git/config` 被拒绝。
- `cargo check -p vaultine`：通过；`vaultine` 新增 `git_sync` 3 项单测（提交说明设备标识掩码、历史说明归类、文档路径固定仓库根目录）。
- `tsc --noEmit`、`vite build`：通过。
- 未做 GitHub 真实私有仓库的联网端到端验证（需用户提供仓库与 PAT）；本地裸仓库已验证 git 命令链路与提交结构，认证头由单测校验编码结果。

## 5. 限制

- GitHub 只支持 HTTPS + Personal Access Token（经典 / 细粒度）；不支持 SSH、Deploy Key、GitHub App 安装令牌。
- 其他托管平台（GitLab、Gitea 等）仍按 `oauth2` 方式尝试，未做验证。
- `CHANGELOG.md` 最多保留 20 条（含本次），更早版本仍在 Git 历史里；`README.md` / `CHANGELOG.md` 为程序自动覆盖，手工改动会在下次同步被还原。
- 仅手动同步会生成 / 更新仓库文档；自动同步与条目级合并仍是 WebDAV 专有能力。
