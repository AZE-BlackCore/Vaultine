/**
 * IPC 封装。
 *
 * - 桌面端（Tauri）：所有调用走 Rust 命令层，主密钥与明文主密码不离开 Rust。
 * - 浏览器（`npm run dev` / 静态预览）：退化为内存 mock，便于单独调 UI；
 *   mock 明确标记 isDesktop=false，界面会提示「演示模式」。
 */
import type {
  BackupInfo,
  BreachReport,
  Entry,
  EntryPreview,
  GenOptions,
  GitCommitInfo,
  GitSyncConfigInput,
  GitSyncOutcome,
  GitSyncStatus,
  HealthReport,
  HelloErrorInfo,
  HelloStatus,
  HotkeyStatus,
  ImportReport,
  NativeHostStatus,
  PhraseOptions,
  SyncConfigInput,
  SyncOutcome,
  SyncStatus,
  TotpCode,
  VaultMeta,
  VaultStatus,
} from './types'
import { t } from './i18n'
import { translateBackendMessage } from './i18n/errors'

export const isDesktop =
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in (window as unknown as Record<string, unknown>)

type InvokeFn = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>

let invokeRef: InvokeFn | null = null

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!invokeRef) {
    const mod = await import('@tauri-apps/api/core')
    invokeRef = mod.invoke as InvokeFn
  }
  try {
    return await invokeRef<T>(cmd, args)
  } catch (e) {
    throw localizeThrown(e)
  }
}

/** 英文界面下把后端抛出的中文错误转成英文；中文界面原样抛出，不改变调用方的分支逻辑。 */
function localizeThrown(e: unknown): unknown {
  if (typeof e === 'string') {
    const msg = translateBackendMessage(e)
    return msg === e ? e : new Error(msg)
  }
  if (e && typeof e === 'object') {
    const o = e as Record<string, unknown>
    if (typeof o.message === 'string') {
      const msg = translateBackendMessage(o.message)
      if (msg !== o.message) return { ...o, message: msg }
    }
  }
  return e
}

const tr = (s: string | null | undefined): string | null | undefined =>
  typeof s === 'string' ? translateBackendMessage(s) : s

function localizeSyncStatus(st: SyncStatus): SyncStatus {
  return st.last_error ? { ...st, last_error: tr(st.last_error) ?? null } : st
}

function localizeGitSyncStatus(st: GitSyncStatus): GitSyncStatus {
  return st.last_error ? { ...st, last_error: tr(st.last_error) ?? null } : st
}

function localizeOutcome<T extends { reason: string }>(o: T): T {
  return { ...o, reason: translateBackendMessage(o.reason) }
}

function localizeHotkeyStatus(st: HotkeyStatus): HotkeyStatus {
  return st.message ? { ...st, message: translateBackendMessage(st.message) } : st
}

function localizeHealth(r: HealthReport): HealthReport {
  return {
    ...r,
    issues: r.issues.map((i) => ({ ...i, reason: translateBackendMessage(i.reason) })),
  }
}

/* ------------------------------------------------------------------ */
/* mock：仅浏览器演示用                                                  */
/* ------------------------------------------------------------------ */

const now = () => Math.floor(Date.now() / 1000)

function seedEntries(): Entry[] {
  const base = now()
  const mk = (
    id: string,
    title: string,
    username: string,
    password: string,
    url: string,
    tags: string[],
    opts: Partial<Entry> = {},
  ): Entry => ({
    id,
    title,
    username,
    password,
    url,
    tags,
    note: '',
    favorite: false,
    created_at: base - 86_400 * 300,
    updated_at: base - 86_400 * 2,
    revision: 3,
    ...opts,
  })

  return [
    mk('m1', 'GitHub', 'dev@vaultine.io', 'gH7$kq2!Pz9#Lw4xVb', 'github.com', [t("开发")], {
      favorite: true,
      totp_secret: 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ',
      note: t("已开启 2FA，恢复码保存在安全笔记中。"),
      updated_at: base - 7_200,
    }),
    mk('m2', 'AWS Console', 'admin@vaultine.io', 'Kx9!mQr4#Tz7@Wp2Ld', 'console.aws.amazon.com', [t("云服务"), t("开发")], {
      favorite: true,
      totp_secret: 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP',
      note: t("生产环境，需配合硬件密钥登录。"),
      updated_at: base - 86_400,
    }),
    mk('m3', 'Figma', 'design@vaultine.io', 'Fig#2024!Team$Core8', 'figma.com', [t("开发")], {
      note: t("团队空间成员账号。"),
      updated_at: base - 86_400 * 3,
    }),
    mk('m4', t("支付宝"), '138****6721', 'abc1234', 'alipay.com', [t("金融"), t("个人")], {
      note: t("建议尽快更换为强密码。"),
      updated_at: base - 86_400 * 8,
    }),
    mk('m5', t("招商银行"), '6225****8310', 'Cmb@8810#Secure', 'cmbchina.com', [t("金融")], {
      note: t("网银登录密码，请勿与支付密码相同。"),
      updated_at: base - 86_400 * 413,
    }),
    mk('m6', 'Notion', 'me@vaultine.io', 'Nt7&vBq3!Hs9$Rd1', 'notion.so', [t("个人")], {
      favorite: true,
      totp_secret: 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP',
      note: t("个人知识库主账号。"),
      updated_at: base - 86_400 * 5,
    }),
    mk('m7', 'Cloudflare', 'ops@vaultine.io', 'Cf5^jLm8@Uv2#Kn6', 'dash.cloudflare.com', [t("云服务"), t("开发")], {
      totp_secret: 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP',
      note: t("API Token 单独存于自定义字段。"),
      updated_at: base - 86_400 * 7,
    }),
    mk('m8', 'NAS WebDAV', 'vaultuser', 'nas#Storage2023', '192.168.1.12:5005', [t("云服务")], {
      note: t("群晖 WebDAV 服务，仅内网可访问。"),
      updated_at: base - 86_400 * 388,
    }),
    mk('m9', t("微信"), 'wxid_vaultine', 'abc1234', 'weixin.qq.com', [t("个人")], {
      note: t("与其他条目重复使用同一密码。"),
      updated_at: base - 86_400 * 21,
    }),
    mk('m10', t("SSH 跳板机"), 'deploy@10.0.3.7', 'ssh-ed25519-key-material', '10.0.3.7:22', [t("开发")], {
      favorite: true,
      note: t("内嵌加密私钥 prod_ed25519。"),
      updated_at: base - 86_400 * 14,
    }),
    mk('m11', 'Google', 'me@gmail.com', 'Gg8$Lp2!Wq7#Zx5m', 'accounts.google.com', [t("个人"), t("云服务")], {
      totp_secret: 'JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP',
      note: t("已启用两步验证。"),
      updated_at: base - 86_400 * 30,
    }),
    mk('m12', t("路由器管理"), 'root', 'admin888', '192.168.1.1', [t("个人")], {
      note: t("默认密码，务必修改。"),
      updated_at: base - 86_400 * 730,
    }),
  ]
}

let mockEntries: Entry[] | null = null
let mockUnlocked = false

function store(): Entry[] {
  if (!mockEntries) mockEntries = seedEntries()
  return mockEntries
}

function strengthOf(pwd: string): number {
  if (!pwd) return 0
  if (pwd.length < 8) return 1
  const bits = mockBits(pwd)
  if (bits >= 90) return 4
  if (bits >= 64) return 3
  if (bits >= 44) return 2
  return 1
}

/** 与 Rust 侧 password_bits 同口径的粗略估算，仅用于演示模式 */
function mockBits(pwd: string): number {
  if (!pwd) return 0
  let pool = 0
  if (/[a-z]/.test(pwd)) pool += 26
  if (/[A-Z]/.test(pwd)) pool += 26
  if (/[0-9]/.test(pwd)) pool += 10
  if (/[^a-zA-Z0-9]/.test(pwd)) pool += 33
  const classes = [/[a-z]/, /[A-Z]/, /[0-9]/, /[^a-zA-Z0-9]/].filter((r) => r.test(pwd)).length
  let bits = pwd.length * Math.log2(Math.max(pool, 2))
  if (classes === 1) bits *= 0.6
  if (/(.)\1\1/.test(pwd)) bits -= 8
  return Math.max(0, Math.round(bits))
}

const COMMON = [
  '123456', 'password', 'passw0rd', 'admin', 'qwerty', 'abc123', 'letmein',
  'welcome', 'iloveyou', '12345678', '111111', '888888', 'a123456', 'woaini',
]

function previewOf(e: Entry): EntryPreview {
  return {
    id: e.id,
    title: e.title,
    username: e.username,
    url: e.url,
    tags: e.tags,
    favorite: e.favorite,
    has_totp: !!e.totp_secret,
    strength: strengthOf(e.password),
    updated_at: e.updated_at,
  }
}

function mockHealth(): HealthReport {
  const list = store()
  const counts = new Map<string, number>()
  for (const e of list) if (e.password) counts.set(e.password, (counts.get(e.password) ?? 0) + 1)

  const stemOf = (pwd: string) => pwd.toLowerCase().replace(/[0-9!@#$%^&*._-]+$/, '')
  const stems = new Map<string, Set<string>>()
  for (const e of list) {
    if (!e.password || e.password.length < 4) continue
    const s = stems.get(stemOf(e.password)) ?? new Set<string>()
    s.add(e.password)
    stems.set(stemOf(e.password), s)
  }

  let weak = 0
  let common = 0
  let reused = 0
  let similar = 0
  let stale = 0
  let insecure = 0
  const issues: HealthReport['issues'] = []
  const rows: HealthReport['entries'] = []
  let lenSum = 0
  let bitsSum = 0

  for (const e of list) {
    const s = strengthOf(e.password)
    const bits = mockBits(e.password)
    lenSum += e.password.length
    bitsSum += bits
    const flags: string[] = []

    if (e.password && s <= 1) {
      weak += 1
      const isCommon = COMMON.some((c) => e.password.toLowerCase().startsWith(c))
      if (isCommon) common += 1
      flags.push(isCommon ? 'common' : 'weak')
      issues.push({
        level: 'high',
        kind: isCommon ? 'common' : 'weak',
        entry_id: e.id,
        title: e.title,
        reason: isCommon ? t("使用了公开字典里的常见口令") : t("强度不足：{0} 位、约 {1} bit", [e.password.length, bits]),
      })
    }
    if ((counts.get(e.password) ?? 0) > 1) {
      reused += 1
      flags.push('reused')
      issues.push({
        level: 'high',
        kind: 'reused',
        entry_id: e.id,
        title: e.title,
        reason: t("与另外 {0} 个条目重复使用同一密码", [(counts.get(e.password) ?? 1) - 1]),
      })
    } else if (e.password.length >= 4 && (stems.get(stemOf(e.password))?.size ?? 0) > 1) {
      similar += 1
      flags.push('similar')
      issues.push({
        level: 'medium',
        kind: 'similar',
        entry_id: e.id,
        title: e.title,
        reason: t("与其他条目只差几个字符（同根词干），改一处就能猜到另一处"),
      })
    }
    const age = Math.floor((now() - e.updated_at) / 86_400)
    if (age > 365) {
      stale += 1
      flags.push('stale')
      issues.push({ level: 'medium', kind: 'stale', entry_id: e.id, title: e.title, reason: t("上次更新于 {0} 天前", [age]) })
    }
    if (/^http:\/\//i.test(e.url.trim())) {
      insecure += 1
      flags.push('http')
      issues.push({
        level: 'medium',
        kind: 'http',
        entry_id: e.id,
        title: e.title,
        reason: t("网站使用明文 HTTP，密码可能在传输途中被截获"),
      })
    }

    rows.push({
      id: e.id,
      title: e.title,
      strength: s,
      bits,
      age_days: age,
      has_totp: !!e.totp_secret,
      flags,
    })
  }

  const n = Math.max(1, list.length)
  const penalty = (weak - common) * 6 + common * 10 + reused * 7 + similar * 4 + stale * 3 + insecure * 2
  const rank: Record<string, number> = { common: 0, weak: 1, reused: 2, similar: 3, stale: 4 }
  issues.sort((a, b) => a.level.localeCompare(b.level) || (rank[a.kind] ?? 5) - (rank[b.kind] ?? 5))

  return {
    score: Math.max(10, 100 - penalty),
    total: list.length,
    weak,
    reused,
    similar,
    stale,
    insecure_url: insecure,
    totp_enabled: list.filter((e) => e.totp_secret).length,
    avg_length: Math.round(lenSum / n),
    avg_bits: Math.round(bitsSum / n),
    issues,
    entries: rows,
  }
}

function mockBreach(): BreachReport {
  const list = store().filter((e) => e.password)
  // 演示：把最弱的两条当成「已泄露」，让交互能走完
  const sorted = [...list].sort((a, b) => strengthOf(a.password) - strengthOf(b.password))
  return {
    checked: list.length,
    skipped: store().length - list.length,
    hits: sorted.slice(0, 2).map((e, i) => ({ entry_id: e.id, title: e.title, count: 13729 + i * 941 })),
  }
}

const mockMeta = (): VaultMeta => ({
  path: t("演示模式 · 未连接桌面端"),
  version: 1,
  revision: 7,
  kdf: { m_cost: 65536, t_cost: 3, p: 4 },
  created_at: now() - 86_400 * 300,
  updated_at: now(),
  unlocked: mockUnlocked,
  entry_count: store().length,
})

/* Native host 的演示状态：浏览器里没法写注册表，这里只模拟交互，界面能走完整流程 */
let mockHostIds: string[] = []
const mockHostBrowsers = () =>
  ['Chrome', 'Edge', 'Chromium'].map((name) => ({ name, registered: mockHostIds.length > 0 }))

function mockNativeHost(): NativeHostStatus {
  return {
    extension_ids: mockHostIds,
    manifest_path: '%LOCALAPPDATA%\\Vaultine\\native-host\\io.vaultine.bridge.json',
    bridge_path: '%LOCALAPPDATA%\\Vaultine\\vaultine-bridge.exe',
    bridge_found: true,
    browsers: mockHostBrowsers(),
  }
}

function mockNativeHostRegister(ids: string[]): NativeHostStatus {
  mockHostIds = ids
  return mockNativeHost()
}

function mockNativeHostUnregister(): NativeHostStatus {
  mockHostIds = []
  return mockNativeHost()
}

/* ------------------------------------------------------------------ */
/* 对外 API                                                            */
/* ------------------------------------------------------------------ */

export const api = {
  async status(): Promise<VaultStatus> {
    if (!isDesktop) return { exists: true, path: mockMeta().path, meta: mockMeta() }
    return invoke<VaultStatus>('app_status')
  },

  async createVault(password: string): Promise<VaultMeta> {
    if (!isDesktop) {
      mockUnlocked = true
      return mockMeta()
    }
    return invoke<VaultMeta>('create_vault', { password })
  },

  async unlock(password: string): Promise<VaultMeta> {
    if (!isDesktop) {
      if (password.length < 4) throw new Error(t('演示模式下请输入至少 4 位密码'))
      mockUnlocked = true
      return mockMeta()
    }
    return invoke<VaultMeta>('unlock_vault', { password })
  },

  async lock(): Promise<void> {
    if (!isDesktop) {
      mockUnlocked = false
      return
    }
    await invoke('lock_vault')
  },

  /**
   * 上报一次「用户有动作」。Rust 侧的空闲看门狗据此判断要不要自动锁定。
   *
   * 调用方自己节流（见 App.tsx）：这个接口每有鼠标移动就打一次 IPC 没有意义。
   */
  async touchActivity(): Promise<void> {
    if (!isDesktop) return
    try {
      await invoke('touch_activity')
    } catch {
      /* 看门狗没跑起来时不影响任何界面行为 */
    }
  },

  async list(): Promise<EntryPreview[]> {
    if (!isDesktop) return store().map(previewOf)
    return invoke<EntryPreview[]>('list_entries')
  },

  async get(id: string): Promise<Entry> {
    if (!isDesktop) {
      const found = store().find((e) => e.id === id)
      if (!found) throw new Error(t('找不到条目'))
      return { ...found }
    }
    return invoke<Entry>('get_entry', { id })
  },

  async save(entry: Entry): Promise<string> {
    if (!isDesktop) {
      if (!entry.id) {
        const fresh: Entry = {
          ...entry,
          id: `local-${Date.now()}`,
          created_at: now(),
          updated_at: now(),
          revision: 1,
        }
        store().unshift(fresh)
        return fresh.id
      }
      const idx = store().findIndex((e) => e.id === entry.id)
      if (idx >= 0) {
        // 与 Rust 侧同口径：密码变了就把旧密码推进历史，最多 5 条
        const old = store()[idx]
        const hist = [...(old.password_history ?? [])]
        if (old.password && old.password !== entry.password) {
          hist.push({ password: old.password, changed_at: now() })
          while (hist.length > 5) hist.shift()
        }
        store()[idx] = { ...entry, password_history: hist, updated_at: now(), revision: entry.revision + 1 }
      } else store().unshift({ ...entry, updated_at: now() })
      return entry.id
    }
    return invoke<string>('save_entry', { entry })
  },

  async remove(id: string): Promise<void> {
    if (!isDesktop) {
      if (mockEntries) mockEntries = mockEntries.filter((e) => e.id !== id)
      return
    }
    await invoke('delete_entry', { id })
  },

  async toggleFavorite(id: string): Promise<boolean> {
    if (!isDesktop) {
      const e = store().find((x) => x.id === id)
      if (!e) throw new Error(t('找不到条目'))
      e.favorite = !e.favorite
      return e.favorite
    }
    return invoke<boolean>('toggle_favorite', { id })
  },

  async totp(id: string): Promise<TotpCode | null> {
    if (!isDesktop) {
      const e = store().find((x) => x.id === id)
      if (!e?.totp_secret) return null
      const period = 30
      const remaining = period - (Math.floor(Date.now() / 1000) % period)
      const slot = Math.floor(Date.now() / 30000)
      const code = String((812455 + slot * 137) % 1_000_000).padStart(6, '0')
      return { code, remaining }
    }
    return invoke<TotpCode | null>('totp_code', { id })
  },

  async health(): Promise<HealthReport> {
    if (!isDesktop) return mockHealth()
    return localizeHealth(await invoke<HealthReport>('vault_health'))
  },

  /** 泄露检测：真机才会真的联网，demo 用固定几条假命中演示交互 */
  async breachCheck(): Promise<BreachReport> {
    if (!isDesktop) return mockBreach()
    return invoke<BreachReport>('breach_check')
  },

  async generate(opts: GenOptions): Promise<string> {
    if (!isDesktop) {
      const pool =
        (opts.upper ? 'ABCDEFGHJKLMNPQRSTUVWXYZ' : '') +
        (opts.lower ? 'abcdefghijkmnopqrstuvwxyz' : '') +
        (opts.digits ? '23456789' : '') +
        (opts.symbols ? '!@#$%^&*()-_=+[]{}:,.?' : '') || 'abcdefghijkmnopqrstuvwxyz'
      const buf = new Uint32Array(opts.length)
      crypto.getRandomValues(buf)
      return Array.from(buf, (v) => pool[v % pool.length]).join('')
    }
    return invoke<string>('generate_password', {
      length: opts.length,
      upper: opts.upper,
      lower: opts.lower,
      digits: opts.digits,
      symbols: opts.symbols,
    })
  },

  /**
   * 全局热键。返回值是「真注册上了没有」——被别的软件占用时 `registered=false`，
   * 界面必须照实提示，不能假装成功。
   */
  async setHotkey(spec: string): Promise<HotkeyStatus> {
    if (!isDesktop) return { spec, registered: false, message: t('演示模式没有系统热键') }
    return localizeHotkeyStatus(await invoke<HotkeyStatus>('set_hotkey', { spec }))
  },

  async hotkeyStatus(): Promise<HotkeyStatus> {
    if (!isDesktop) return { spec: '', registered: false, message: t('演示模式没有系统热键') }
    return localizeHotkeyStatus(await invoke<HotkeyStatus>('hotkey_status'))
  },

  /**
   * 口令短语（`correct horse battery staple` 式）。
   * 与随机密码共用 Rust 侧生成器，桌面端和演示模式的词表口径一致。
   */
  async passphrase(opts: PhraseOptions): Promise<string> {
    if (!isDesktop) {
      const words = [
        'amber', 'anchor', 'basket', 'beacon', 'cabin', 'carpet', 'cobalt', 'comet',
        'copper', 'coral', 'crystal', 'daisy', 'ember', 'falcon', 'fern', 'flint',
        'garnet', 'harbor', 'hazel', 'indigo', 'ivory', 'jade', 'kettle', 'lantern',
        'maple', 'marlin', 'meadow', 'nectar', 'olive', 'onyx', 'opal', 'pepper',
        'quartz', 'raven', 'ridge', 'saffron', 'silver', 'spruce', 'timber', 'tulip',
        'umber', 'velvet', 'walnut', 'willow', 'yarrow', 'zephyr', 'zinc', 'zinnia',
      ]
      const n = Math.max(4, Math.min(12, opts.words))
      const buf = new Uint32Array(n)
      crypto.getRandomValues(buf)
      const sep = ['-', '.', '_', ' '].includes(opts.separator) ? opts.separator : '-'
      return Array.from(buf, (v) => words[v % words.length]).join(sep)
    }
    return invoke<string>('generate_passphrase', { words: opts.words, separator: opts.separator })
  },

  /**
   * 更换主密码。旧密码一定在 Rust 侧校验（恒定时间比较派生出的密钥），
   * 哪怕当前是解锁状态——否则碰到没锁屏的窗口就能把库改成别人的密码。
   * 成功后密钥已换成新口令派生的那份，当前会话继续可用，不用重新解锁。
   */
  async changePassword(oldPassword: string, newPassword: string): Promise<void> {
    if (!isDesktop) {
      if (oldPassword.length < 4) throw new Error(t('旧密码不正确'))
      return
    }
    // 该命令在 Rust 侧声明 rename_all = "snake_case"，参数键名必须用下划线形式
    await invoke('change_password', { old_password: oldPassword, new_password: newPassword })
  },

  /**
   * 历史版本列表。每次保存前都会把上一版整份留在 `history/`，最多 5 份；
   * 只读明文头，锁定状态下也能列。
   */
  async listBackups(): Promise<BackupInfo[]> {
    if (!isDesktop) return []
    // 命令声明 rename_all = "snake_case"，但这里没有参数
    return invoke<BackupInfo[]>('list_backups')
  },

  /**
   * 回滚到某个历史版本。恢复后保险库会回到锁定状态——回滚后的文件可能属于
   * 换密码之前的那一版，内存里的密钥不一定还能开它。
   */
  async restoreBackup(name: string): Promise<void> {
    if (!isDesktop) throw new Error(t('演示模式没有历史版本'))
    await invoke('restore_backup', { name })
  },

  /**
   * 预览某个历史版本里的条目（标题 / 账号 / 标签，不含密码）。
   *
   * 用的是当前会话的文件密钥，所以换过主密码的旧备份会明确报错——那是「旧主密码加密」，
   * 不是文件坏了。演示模式没有历史版本，直接给一条提示。
   */
  async previewBackup(name: string): Promise<EntryPreview[]> {
    if (!isDesktop) throw new Error(t('演示模式没有历史版本'))
    return invoke<EntryPreview[]>('backup_preview', { name })
  },

  /**
   * 导出到用户选定的路径，返回导出条数。
   * `includeSecrets=false` 时后端不会把密码与 TOTP 写进文件。
   */
  async exportEntries(format: 'csv' | 'json', includeSecrets: boolean, path: string): Promise<number> {
    if (!isDesktop) throw new Error(t('演示模式不支持导出'))
    return invoke<number>('export_entries', { format, include_secrets: includeSecrets, path })
  },

  /**
   * 从文件导入条目。格式由后端按内容判断：Bitwarden（JSON / CSV）、本程序导出、通用 CSV。
   * `source` 是识别结果，界面据此显示「这份文件被当成什么处理了」。
   */
  async importFile(path: string): Promise<ImportReport> {
    if (!isDesktop) throw new Error(t('演示模式不支持导入'))
    return invoke<ImportReport>('import_file', { path })
  },

  /**
   * 关闭窗口时是否收进托盘。偏好存在 localStorage，启动时推给 Rust，
   * 因为「点关闭按钮」这件事发生在 Rust 侧，前端等不到那一刻。
   */
  async setCloseToTray(enabled: boolean): Promise<void> {
    if (!isDesktop) return
    try {
      await invoke('set_close_to_tray', { enabled })
    } catch {
      /* 设置失败不影响其他功能，退回默认（收进托盘） */
    }
  },

  /**
   * 浏览器插件请求保存新凭据时，用户在确认框里的答复。
   *
   * 这是唯一能让 bridge 继续落库的信号：Rust 侧在收到 `true` 之前不写库，
   * 所以网页脚本没办法「静默往库里塞一条」。
   */
  async confirmBridgeSave(rid: string, accept: boolean): Promise<boolean> {
    if (!isDesktop) return false
    try {
      return await invoke<boolean>('confirm_bridge_save', { rid, accept })
    } catch {
      return false
    }
  },

  /* ---------------------------------------------------------------- 同步 */

  async syncStatus(): Promise<SyncStatus> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeSyncStatus(await invoke<SyncStatus>('sync_status'))
  },

  /** 保存配置。密码为 `null` 时沿用已存的那个，为 `''` 时清除。 */
  async syncSaveConfig(config: SyncConfigInput): Promise<SyncStatus> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeSyncStatus(await invoke<SyncStatus>('sync_save_config', { config }))
  },

  /** 只测连通性，不保存。返回一句可展示的成功文案。 */
  async syncTest(config: SyncConfigInput): Promise<string> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return translateBackendMessage(await invoke<string>('sync_test', { config }))
  },

  async syncNow(direction: 'auto' | 'upload' | 'download' = 'auto'): Promise<SyncOutcome> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeOutcome(await invoke<SyncOutcome>('sync_now', { direction }))
  },

  async syncDisconnect(): Promise<SyncStatus> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeSyncStatus(await invoke<SyncStatus>('sync_disconnect'))
  },

  /** 设置自动同步间隔（分钟），0 = 只手动。同时解除冲突暂停。 */
  async syncSetAuto(minutes: number): Promise<SyncStatus> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeSyncStatus(await invoke<SyncStatus>('sync_set_auto', { minutes }))
  },

  /* ------------------------------------------------------------- Git 仓库同步 */

  async gitSyncStatus(): Promise<GitSyncStatus> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeGitSyncStatus(await invoke<GitSyncStatus>('git_sync_status'))
  },

  /** 保存配置。令牌为 `null` 时沿用已存的那个，为 `''` 时清除。 */
  async gitSyncSaveConfig(config: GitSyncConfigInput): Promise<GitSyncStatus> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeGitSyncStatus(await invoke<GitSyncStatus>('git_sync_save_config', { config }))
  },

  async gitSyncTest(config: GitSyncConfigInput): Promise<string> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return translateBackendMessage(await invoke<string>('git_sync_test', { config }))
  },

  async gitSyncNow(direction: 'auto' | 'upload' | 'download' = 'auto'): Promise<GitSyncOutcome> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeOutcome(await invoke<GitSyncOutcome>('git_sync_now', { direction }))
  },

  async gitSyncDisconnect(): Promise<GitSyncStatus> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeGitSyncStatus(await invoke<GitSyncStatus>('git_sync_disconnect'))
  },

  /** 仓库里改过保险库文件的提交，新的在前。 */
  async gitSyncHistory(limit = 20): Promise<GitCommitInfo[]> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return invoke<GitCommitInfo[]>('git_sync_history', { limit })
  },

  /** 恢复某个历史版本：本地被替换，同时在仓库里生成一个新提交。 */
  async gitSyncRestore(commit: string): Promise<GitSyncOutcome> {
    if (!isDesktop) throw new Error(t('演示模式没有同步'))
    return localizeOutcome(await invoke<GitSyncOutcome>('git_sync_restore', { commit }))
  },
  /* ------------------------------------------------------- Windows Hello */

  async helloStatus(): Promise<HelloStatus> {
    if (!isDesktop) {
      return { available: false, configured: false, detail: t('演示模式不支持 Windows Hello') }
    }
    const st = await invoke<HelloStatus>('hello_status')
    return { ...st, detail: translateBackendMessage(st.detail) }
  },

  /** 开启：Rust 侧先用主密码校验身份，再弹 Hello 对话框，最后封存文件密钥。 */
  async helloEnable(password: string): Promise<void> {
    if (!isDesktop) throw new Error('演示模式不支持 Windows Hello')
    try {
      await invoke('hello_enable', { password })
    } catch (e) {
      throw normalizeHelloError(e)
    }
  },

  async helloDisable(): Promise<void> {
    if (!isDesktop) return
    await invoke('hello_disable')
  },

  /** 用 Hello 解锁。失败抛 `{ code, message }`，调用方按 code 分支。 */
  async helloUnlock(): Promise<VaultMeta> {
    if (!isDesktop) throw new Error('演示模式不支持 Windows Hello')
    try {
      return await invoke<VaultMeta>('hello_unlock')
    } catch (e) {
      throw normalizeHelloError(e)
    }
  },

  /* ------------------------------------------------- Native Messaging host */

  async nativeHostStatus(): Promise<NativeHostStatus> {
    if (!isDesktop) return mockNativeHost()
    return invoke<NativeHostStatus>('native_host_status')
  },

  /** 把用户填的扩展 ID（一到三个）写进 manifest 与三个 HKCU 根键；覆盖写，不追加。 */
  async nativeHostRegister(extensionIds: string[]): Promise<NativeHostStatus> {
    const ids = [...new Set(extensionIds.map((s) => s.trim().toLowerCase()).filter(Boolean))]
    if (ids.length === 0) throw new Error(t('至少填一个扩展 ID'))
    // 前端先挡一次：ID 手抄容易错位，回到 Rust 再报错体验太绕
    for (const id of ids) {
      if (!/^[a-p]{32}$/.test(id)) throw new Error(t('扩展 ID 格式不对：{0}', [id]))
    }
    if (!isDesktop) return mockNativeHostRegister(ids)
    return invoke<NativeHostStatus>('native_host_register', { extensionIds: ids })
  },

  async nativeHostUnregister(): Promise<NativeHostStatus> {
    if (!isDesktop) return mockNativeHostUnregister()
    return invoke<NativeHostStatus>('native_host_unregister')
  },

  /**
   * 敏感文本复制：写入与到期清除都在 Rust 侧完成，清除前比对内容，
   * 不会像 WebView 那样「读不到就无条件清空」而误伤用户后来复制的内容。
   */
  async copySecret(text: string, clearAfterMs: number): Promise<boolean> {
    if (!isDesktop) return false
    try {
      await invoke('copy_secret', { text, clearAfterMs })
      return true
    } catch {
      return false
    }
  },
}

function normalizeHelloError(e: unknown): HelloErrorInfo {
  if (e && typeof e === 'object' && 'code' in e) {
    const o = e as { code?: unknown; message?: unknown }
    return { code: String(o.code ?? 'failed'), message: translateBackendMessage(String(o.message ?? '')) }
  }
  return { code: 'failed', message: typeof e === 'string' ? translateBackendMessage(e) : String(e) }
}

export function isHelloError(e: unknown): e is HelloErrorInfo {
  return !!e && typeof e === 'object' && typeof (e as HelloErrorInfo).code === 'string'
}

export { strengthOf }
