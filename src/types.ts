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

export interface Entry {
  id: string
  title: string
  username: string
  password: string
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
  entry_id: string
  title: string
  reason: string
}

export interface HealthReport {
  score: number
  total: number
  weak: number
  reused: number
  stale: number
  totp_enabled: number
  avg_length: number
  issues: HealthIssue[]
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

/** 一份历史版本（history/ 下的完整加密文件） */
export interface BackupInfo {
  name: string
  revision: number
  updated_at: number
  size: number
}