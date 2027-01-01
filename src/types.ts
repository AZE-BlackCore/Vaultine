export interface EntryPreview {
  id: string
  title: string
  username: string
  url: string
  tags: string[]
  favorite: boolean
  has_totp: boolean
  strength: number
  updated_at: number
}

/** 条目级旧密码：改密后自动追加，最多 5 条，导出时不带出 */
export interface PasswordHistory {
  password: string
  /** 被替换掉的时刻（秒） */
  changed_at: number
}

export interface Entry {
  id: string
  title: string
  username: string
  password: string
  /** 改密时由后端自动维护，前端只读展示，提交时原样带回 */
  password_history?: PasswordHistory[]
  url: string
  /** 额外入口（同一账号的多套子域）。主网址仍放在 url，这两个字段合并参与插件匹配 */
  urls?: string[]
  tags: string[]
  note: string
  totp_secret?: string | null
  favorite: boolean
  created_at: number
  updated_at: number
  revision: number
}

/** 导入结果。`source` 是后端按内容识别出的来源，例如「Bitwarden JSON」 */
export interface ImportReport {
  added: number
  skipped: number
  source: string
  /** 认出来但没落成条目的行数（空行、只有标题的占位） */
  dropped: number
}

export interface KdfParams {
  m_cost: number
  t_cost: number
  p: number
}

export interface VaultMeta {
  path: string
  version: number
  revision: number
  kdf: KdfParams
  created_at: number
  updated_at: number
  unlocked: boolean
  entry_count: number
}

export interface VaultStatus {
  exists: boolean
  path: string
  meta: VaultMeta | null
}

export interface HealthIssue {
  level: 'high' | 'medium' | string
  /** common | weak | reused | similar | stale | http */
  kind: string
  entry_id: string
  title: string
  reason: string
}

/** 单条目的体检结果，列表直接渲染 */
export interface HealthEntry {
  id: string
  title: string
  /** 0 空密码 · 1 弱 · 2 一般 · 3 良好 · 4 强 */
  strength: number
  /** 估算熵（bit） */
  bits: number
  age_days: number
  has_totp: boolean
  flags: string[]
}

export interface HealthReport {
  score: number
  total: number
  weak: number
  reused: number
  similar: number
  stale: number
  insecure_url: number
  totp_enabled: number
  avg_length: number
  avg_bits: number
  issues: HealthIssue[]
  entries: HealthEntry[]
}

/** 泄露检测：只发 SHA-1 前 5 位，命中的条目才回来 */
export interface BreachHit {
  entry_id: string
  title: string
  count: number
}

export interface BreachReport {
  checked: number
  skipped: number
  hits: BreachHit[]
}

export interface TotpCode {
  code: string
  remaining: number
}

export interface GenOptions {
  length: number
  upper: boolean
  lower: boolean
  digits: boolean
  symbols: boolean
}

/** 全局热键的真实状态：注册被占用时 registered=false，界面要照实显示 */
export interface HotkeyStatus {
  spec: string
  registered: boolean
  message: string
}

export interface PhraseOptions {
  words: number
  separator: string
}

/** 一份历史版本（history/ 下的完整加密文件） */
export interface BackupInfo {
  name: string
  revision: number
  updated_at: number
  size: number
}
/** 远端文件在服务器上的可见信息（只有 PROPFIND 能拿到的字段） */
export interface RemoteStamp {
  etag: string | null
  len: number
  modified: string | null
}

export interface SyncStatus {
  configured: boolean
  enabled: boolean
  base_url: string
  username: string
  remote_path: string
  allow_insecure: boolean
  https: boolean
  has_password: boolean
  last_synced_at: number | null
  last_error: string | null
  local_revision: number | null
  last_sync_remote: RemoteStamp | null
  /** 自动同步间隔（分钟），0 = 只手动 */
  auto_minutes: number
  /** 自动同步因冲突暂停中 */
  auto_paused: boolean
}

export type SyncAction = 'uploaded' | 'downloaded' | 'up_to_date' | 'conflict' | 'merged'

export interface SyncOutcome {
  action: SyncAction
  reason: string
  remote_revision: number | null
  remote_device: string | null
  at: number
}

export interface SyncConfigInput {
  enabled: boolean
  base_url: string
  username: string
  remote_path: string
  allow_insecure: boolean
  /** `null` 表示沿用已保存的密码；`''` 表示清除 */
  password: string | null
}

/* ---------------------------------------------------------- Git 仓库同步 */

export interface GitSyncStatus {
  configured: boolean
  enabled: boolean
  repo_url: string
  /** 目标平台：由仓库地址主机名识别，`github` 或 `gitcode` */
  provider: 'github' | 'gitcode'
  branch: string
  remote_path: string
  has_token: boolean
  git_available: boolean
  last_synced_at: number | null
  last_error: string | null
  last_commit: string | null
  local_revision: number | null
}

export type GitSyncAction = 'uploaded' | 'downloaded' | 'up_to_date' | 'conflict' | 'restored'

export interface GitSyncOutcome {
  action: GitSyncAction
  reason: string
  commit: string | null
  remote_revision: number | null
  remote_device: string | null
  at: number
}

/** 仓库里的一个版本：一次提交对应一份 `.vault` 快照 */
export interface GitCommitInfo {
  hash: string
  short: string
  /** 提交时间（Unix 秒） */
  time: number
  subject: string
  size: number
}

export interface GitSyncConfigInput {
  enabled: boolean
  repo_url: string
  branch: string
  remote_path: string
  /** `null` 表示沿用已保存的令牌；`''` 表示清除 */
  token: string | null
}

/** Windows Hello 解锁的可用状态 */
export interface HelloStatus {
  /** 这台机器 / 这个账户能不能用（有 PIN 或已录入生物识别） */
  available: boolean
  /** 是否已经为本库开启过 Hello 解锁 */
  configured: boolean
  /** 直接显示在设置项下面的说明 */
  detail: string
}

/**
 * Hello 命令的失败形状。`code` 用来分支，`message` 直接给人看：
 * - `not_enabled` 没开启 · `stale` 材料失效（改过主密码 / 换过库，需重新开启）
 * - `cancelled` 用户取消 · `denied` 验证未通过 · `unavailable` 不可用 · `wrong_password` 主密码错
 */
export interface HelloErrorInfo {
  code: string
  message: string
}
/** 一个浏览器根键的注册情况（Chrome / Edge / Chromium 各一条） */
export interface BrowserBinding {
  name: string
  registered: boolean
}

/**
 * Native Messaging host 的注册状态。
 * `extension_ids` 取自写下的 manifest：空数组表示还没有任何扩展被放行；
 * 三个浏览器加载同一份扩展目录时通常只有一条，装在不同路径时会是各自一条。
 */
export interface NativeHostStatus {
  extension_ids: string[]
  manifest_path: string
  bridge_path: string
  bridge_found: boolean
  browsers: BrowserBinding[]
}
