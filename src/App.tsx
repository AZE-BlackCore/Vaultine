import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { api, isDesktop, isHelloError } from './api'
import type { Entry, EntryPreview, GenOptions, HealthReport, HelloStatus, PhraseOptions, TotpCode, VaultMeta, VaultStatus } from './types'
import { copyToClipboard } from './format'
import { readCloseToTray, readHotkey, readTheme, writeHotkey, writeTheme } from './prefs'
import type { ThemeId } from './prefs'
import LockScreen from './components/LockScreen'
import Sidebar from './components/Sidebar'
import Topbar from './components/Topbar'
import EntryList from './components/EntryList'
import DetailPanel from './components/DetailPanel'
import HealthView from './components/HealthView'
import SyncView from './components/SyncView'
import AboutView from './components/AboutView'
import GenModal from './components/GenModal'
import SettingsModal from './components/SettingsModal'
import PortabilityModal from './components/PortabilityModal'
import BridgeSaveModal from './components/BridgeSaveModal'
import type { BridgeSaveRequest } from './components/BridgeSaveModal'
import WindowControls from './components/WindowControls'
import { localeTag, t, useLang } from './i18n'
import { translateBackendMessage } from './i18n/errors'

type View = 'vault' | 'health' | 'sync' | 'about'

export default function App() {
  // 订阅界面语言：切换语言时根组件重渲染，整棵树里的 t(...) 随之刷新
  useLang()
  const [status, setStatus] = useState<VaultStatus | null>(null)
  const [locked, setLocked] = useState(true)
  const [meta, setMeta] = useState<VaultMeta | null>(null)
  const [busy, setBusy] = useState(false)
  const [authError, setAuthError] = useState<string | null>(null)

  const [entries, setEntries] = useState<EntryPreview[]>([])
  const [report, setReport] = useState<HealthReport | null>(null)

  const [view, setView] = useState<View>('vault')
  const [filter, setFilter] = useState<'all' | 'fav'>('all')
  const [tag, setTag] = useState<string | null>(null)
  const [query, setQuery] = useState('')

  const [activeId, setActiveId] = useState<string | null>(null)
  const [detail, setDetail] = useState<Entry | null>(null)
  const [isNew, setIsNew] = useState(false)
  const [totp, setTotp] = useState<TotpCode | null>(null)

  const [genOpen, setGenOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [portabilityOpen, setPortabilityOpen] = useState(false)
  const [bridgeSave, setBridgeSave] = useState<BridgeSaveRequest | null>(null)
  const [toastMsg, setToastMsg] = useState('')
  const [hello, setHello] = useState<HelloStatus | null>(null)
  const [theme, setTheme] = useState<ThemeId>(readTheme)

  const toastTimer = useRef<number | null>(null)
  const toast = useCallback((msg: string) => {
    setToastMsg(msg)
    if (toastTimer.current) window.clearTimeout(toastTimer.current)
    toastTimer.current = window.setTimeout(() => setToastMsg(''), 2200)
  }, [])

  const refresh = useCallback(async () => {
    const [list, health] = await Promise.all([api.list(), api.health()])
    setEntries(list)
    setReport(health)
  }, [])

  useEffect(() => {
    api
      .status()
      .then((s) => setStatus(s))
      .catch((e) => setAuthError(String(e)))
  }, [])

  /* Hello 状态要在锁屏就拿到：按钮显不显示取决于它 */
  const refreshHello = useCallback(async () => {
    try {
      setHello(await api.helloStatus())
    } catch {
      setHello(null)
    }
  }, [])

  useEffect(() => {
    void refreshHello()
  }, [refreshHello])

  /* TOTP 每秒刷新 */
  useEffect(() => {
    if (!activeId || !detail?.totp_secret) {
      setTotp(null)
      return
    }
    let alive = true
    const tick = () => {
      api.totp(activeId).then((c) => {
        if (alive) setTotp(c)
      })
    }
    tick()
    const timer = window.setInterval(tick, 1000)
    return () => {
      alive = false
      window.clearInterval(timer)
    }
  }, [activeId, detail?.totp_secret])

  /* Ctrl/Cmd + K 聚焦搜索 */
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        document.querySelector<HTMLInputElement>('.search input')?.focus()
      }
      if (e.key === 'Escape') {
        setGenOpen(false)
        setSettingsOpen(false)
        setPortabilityOpen(false)
      }
    }
    window.addEventListener('keydown', handler)
    return () => window.removeEventListener('keydown', handler)
  }, [])

  const handleUnlock = async (password: string) => {
    setBusy(true)
    setAuthError(null)
    try {
      const m = await api.unlock(password)
      setMeta(m)
      setLocked(false)
      await refresh()
    } catch (e) {
      setAuthError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const handleHelloUnlock = async () => {
    if (busy) return
    setBusy(true)
    setAuthError(null)
    try {
      const m = await api.helloUnlock()
      setMeta(m)
      setLocked(false)
      await refresh()
    } catch (e) {
      if (isHelloError(e)) {
        // 取消不算错误：用户自己关掉了系统对话框
        if (e.code === 'cancelled') {
          setAuthError(null)
        } else if (e.code === 'stale') {
          // 材料失效（改过主密码 / 换过库）：按钮要一起收掉，否则用户会一直点
          setAuthError(`${e.message}`)
          void refreshHello()
        } else if (e.code === 'not_enabled') {
          setAuthError(t("Windows Hello 解锁未开启，请用主密码解锁后在安全设置里开启"))
          void refreshHello()
        } else if (e.code === 'no_vault') {
          // 库不存在：Hello 不负责创建，按钮马上收掉，回到「创建保险库」这一条路
          setAuthError(t("还没有保险库，请先用主密码创建"))
          void refreshHello()
        } else {
          setAuthError(e.message)
        }
      } else {
        setAuthError(String(e))
      }
    } finally {
      setBusy(false)
    }
  }

  const helloEnable = async (password: string) => {
    await api.helloEnable(password)
    await refreshHello()
    toast(t("已开启 Windows Hello 解锁"))
  }

  const helloDisable = async () => {
    await api.helloDisable()
    await refreshHello()
    toast(t("已关闭 Windows Hello 解锁"))
  }

  const handleCreate = async (password: string) => {
    setBusy(true)
    setAuthError(null)
    try {
      const m = await api.createVault(password)
      setMeta(m)
      setLocked(false)
      await refresh()
      toast(t("保险库已创建 · 密钥仅驻留内存"))
    } catch (e) {
      setAuthError(String(e))
    } finally {
      setBusy(false)
    }
  }

  /* 锁屏后要清掉的前端状态。抽出来是因为锁定有两条触发路径：
     界面上的锁定按钮，和托盘菜单里的「锁定保险库」（那条路径由 Rust 先擦密钥再发事件）。 */
  const resetAfterLock = useCallback(() => {
    setLocked(true)
    setEntries([])
    setReport(null)
    setDetail(null)
    setActiveId(null)
    setTotp(null)
    setView('vault')
    setFilter('all')
    setTag(null)
    setQuery('')
    setSettingsOpen(false)
    setPortabilityOpen(false)
    setBridgeSave(null)
  }, [])

  const decideBridgeSave = useCallback(
    async (accept: boolean) => {
      const req = bridgeSave
      if (!req) return
      setBridgeSave(null)
      const handled = await api.confirmBridgeSave(req.rid, accept)
      if (!handled) {
        toast(t("这条保存请求已失效（可能等待超时），请在浏览器里重新点保存"))
        return
      }
      if (accept) {
        toast(t("已写入「{0}」", [req.title]))
        await refresh()
      }
    },
    [bridgeSave, refresh, toast],
  )

  const lockApp = useCallback(async () => {
    await api.lock()
    // 锁定时把页面状态清干净，避免解锁后的明文继续留在前端内存里
    resetAfterLock()
    try {
      await navigator.clipboard.writeText('')
    } catch {
      /* 清不掉就算了，不能因为剪贴板权限阻塞锁定 */
    }
  }, [resetAfterLock])

  /* 托盘菜单「锁定保险库」：密钥已经在 Rust 侧擦掉了，这里只清界面 */
  useEffect(() => {
    if (!isDesktop) return
    let unlisten: (() => void) | undefined
    let gone = false
    void import('@tauri-apps/api/event')
      .then(({ listen }) => listen('vault-locked', () => resetAfterLock()))
      .then((un) => {
        if (gone) un()
        else unlisten = un
      })
      .catch(() => {
        /* 事件通道不可用时，用户仍可用界面上的锁定按钮 */
      })
    return () => {
      gone = true
      unlisten?.()
    }
  }, [resetAfterLock])

  /* 同步把本地库换掉了：内存里那把密钥对应的是旧文件，必须回到锁定界面重新解锁。
     Rust 侧已经先清掉了 Vault 对象，这里只负责把界面状态一起收干净。 */
  useEffect(() => {
    if (!isDesktop) return
    let unlisten: (() => void) | undefined
    let gone = false
    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen('vault-replaced', () => {
          resetAfterLock()
          api
            .status()
            .then((s) => setStatus(s))
            .catch(() => {})
          toast(t("已换成远端版本，请用主密码重新解锁"))
        }),
      )
      .then((un) => {
        if (gone) un()
        else unlisten = un
      })
      .catch(() => {})
    return () => {
      gone = true
      unlisten?.()
    }
  }, [resetAfterLock, toast])

  /* 把「关闭窗口时收进托盘」的偏好推给 Rust：点关闭按钮的是系统，前端等不到那一刻 */
  useEffect(() => {
    if (!isDesktop) return
    void api.setCloseToTray(readCloseToTray())
  }, [])

  /* 全局热键：启动时把上次用的键注册上。被别的软件占用是常见情况，
     必须照实提示——否则用户按了没反应，会以为程序坏了。 */
  useEffect(() => {
    if (!isDesktop) return
    let alive = true
    api
      .setHotkey(readHotkey())
      .then((st) => {
        if (alive && !st.registered) toast(t("{0}（可在安全设置里换一个）", [st.message]))
      })
      .catch((e) => {
        if (alive) toast(t("全局热键没注册上：{0}", [String(e)]))
      })
    let unlisten: (() => void) | undefined
    let gone = false
    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen<{ registered: boolean; message: string }>('vaultine://hotkey', (e) => {
          if (!e.payload.registered) toast(translateBackendMessage(e.payload.message))
        }),
      )
      .then((un) => {
        if (gone) un()
        else unlisten = un
      })
      .catch(() => {})
    return () => {
      alive = false
      gone = true
      unlisten?.()
    }
  }, [toast])

  /* 热键唤出：窗口已由 Rust 侧顶到前台，这里只负责把焦点落到该落的地方——
     锁着落在主密码框，解锁了就落在搜索框（这样「按键 → 打字 → 回车」一步到位）。 */
  useEffect(() => {
    if (!isDesktop) return
    let unlisten: (() => void) | undefined
    let gone = false
    const sel = locked ? '.lock-card input' : '.search input'
    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen('vaultine://summon', () => {
          const el = document.querySelector<HTMLInputElement>(sel)
          if (el) el.focus()
          // 窗口刚被顶到前台时 WebView 可能还压在别的窗口后面，下一帧再补一次
          else requestAnimationFrame(() => document.querySelector<HTMLInputElement>(sel)?.focus())
        }),
      )
      .then((un) => {
        if (gone) un()
        else unlisten = un
      })
      .catch(() => {})
    return () => {
      gone = true
      unlisten?.()
    }
  }, [locked])

  /* 锁屏 / 休眠导致的自动锁定：密钥已在 Rust 侧擦掉，这里清界面并说明原因 */
  useEffect(() => {
    if (!isDesktop) return
    let unlisten: (() => void) | undefined
    let gone = false
    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen<string>('vaultine://system-lock', (e) => {
          resetAfterLock()
          toast(
            e.payload === 'suspend'
              ? t("系统进入休眠，保险库已自动锁定")
              : e.payload === 'monitor-off'
                ? t("屏幕已关闭，保险库已自动锁定")
                : t("系统锁屏，保险库已自动锁定"),
          )
        }),
      )
      .then((un) => {
        if (gone) un()
        else unlisten = un
      })
      .catch(() => {})
    return () => {
      gone = true
      unlisten?.()
    }
  }, [resetAfterLock, toast])

  /* 在设置里改热键：先写本地偏好再交给 Rust 注册，失败就把真状态回给界面 */
  const applyHotkey = async (spec: string) => {
    const st = await api.setHotkey(spec)
    if (st.registered) writeHotkey(st.spec)
    return st
  }

  /* 浏览器插件请求保存凭据：只在用户点确认后才落库（Rust 侧在等这个答复） */
  useEffect(() => {
    if (!isDesktop) return
    let unlisten: (() => void) | undefined
    let gone = false
    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        listen<BridgeSaveRequest>('bridge-save-request', (e) => {
          setBridgeSave(e.payload)
        }),
      )
      .then((un) => {
        if (gone) un()
        else unlisten = un
      })
      .catch(() => {})
    return () => {
      gone = true
      unlisten?.()
    }
  }, [])

  /* 条目被插件写入后刷新列表，否则界面上看不到刚存的那条 */
  useEffect(() => {
    if (!isDesktop || locked) return
    let unlisten: (() => void) | undefined
    let gone = false
    void import('@tauri-apps/api/event')
      .then(({ listen }) => listen('vault-changed', () => void refresh()))
      .then((un) => {
        if (gone) un()
        else unlisten = un
      })
      .catch(() => {})
    return () => {
      gone = true
      unlisten?.()
    }
  }, [locked, refresh])

  /* 空闲自动锁定：
   桌面端以 Rust 看门狗为准（窗口收进托盘后 WebView2 会节流渲染进程的定时器，
   纯前端计时可能被推迟很久），这里只负责把「有动作」上报过去，并给浏览器演示模式
   留一条同样的本地计时。两条路径锁的是同一个保险库，谁先到算谁。 */
  useEffect(() => {
    if (locked) return
    const IDLE_LOCK_MS = 10 * 60 * 1000
    let timer = 0
    let lastReport = 0
    const reset = () => {
      window.clearTimeout(timer)
      if (!isDesktop) {
        timer = window.setTimeout(() => {
          void lockApp()
        }, IDLE_LOCK_MS)
        return
      }
      // 上报节流 10 秒：一次鼠标移动打一次 IPC 没有意义，而 10 秒的粒度足够准
      const now = Date.now()
      if (now - lastReport < 10_000) return
      lastReport = now
      void api.touchActivity()
    }
    const events = ['mousemove', 'mousedown', 'keydown', 'wheel', 'touchstart', 'focus']
    const handler = reset as EventListener
    events.forEach((e) => window.addEventListener(e, handler, { passive: true }))
    reset()
    return () => {
      window.clearTimeout(timer)
      events.forEach((e) => window.removeEventListener(e, handler))
    }
  }, [locked, lockApp])

  const selectEntry = async (id: string) => {
    setActiveId(id)
    setIsNew(false)
    try {
      const e = await api.get(id)
      setDetail(e)
    } catch (err) {
      toast(String(err))
    }
  }

  const newEntry = () => {
    const ts = Math.floor(Date.now() / 1000)
    setDetail({
      id: '',
      title: '',
      username: '',
      password: '',
      password_history: [],
      url: '',
      tags: [],
      note: '',
      totp_secret: null,
      favorite: false,
      created_at: ts,
      updated_at: ts,
      revision: 1,
    })
    setIsNew(true)
    setActiveId(null)
  }

  const saveEntry = async (entry: Entry) => {
    const id = await api.save(entry)
    await refresh()
    setIsNew(false)
    setActiveId(id)
    const fresh = await api.get(id)
    setDetail(fresh)
    toast(t("已保存到本地保险库"))
  }

  const deleteEntry = async (id: string) => {
    await api.remove(id)
    setDetail(null)
    setActiveId(null)
    await refresh()
    toast(t("条目已删除"))
  }

  const toggleFav = async (id: string) => {
    const fav = await api.toggleFavorite(id)
    await refresh()
    setDetail((d) => (d && d.id === id ? { ...d, favorite: fav } : d))
  }

  /** secret=true 的文本（密码、TOTP）复制 60 秒后自动从剪贴板清除 */
  const copy = async (text: string, msg: string, secret = false) => {
    const ok = await copyToClipboard(text, secret ? 60_000 : 0)
    toast(ok ? msg : t("复制失败，请手动选择文本"))
  }

  const filtered = useMemo(() => {
    let list = entries
    if (filter === 'fav') list = list.filter((e) => e.favorite)
    if (tag) list = list.filter((e) => e.tags.includes(tag))
    if (query.trim()) {
      const q = query.trim().toLowerCase()
      list = list.filter((e) =>
        `${e.title} ${e.username} ${e.url} ${e.tags.join(' ')}`.toLowerCase().includes(q),
      )
    }
    return [...list].sort((a, b) => b.updated_at - a.updated_at)
  }, [entries, filter, tag, query])

  const listTitle = query ? t("搜索结果") : tag ?? (filter === 'fav' ? t("收藏") : t("全部条目"))

  /* 侧栏分类由条目里的标签实时聚合，条数多的排前面，同数量按名称排 */
  const tagBuckets = useMemo(() => {
    const m = new Map<string, number>()
    for (const e of entries) {
      for (const tg of e.tags) {
        const name = tg.trim()
        if (name) m.set(name, (m.get(name) ?? 0) + 1)
      }
    }
    return [...m.entries()]
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0], localeTag()))
      .map(([name, count]) => ({ name, count }))
  }, [entries])

  /* 选中的标签被删空后，别把列表停在一个不存在的分类上 */
  useEffect(() => {
    if (tag && !tagBuckets.some((x) => x.name === tag)) setTag(null)
  }, [tag, tagBuckets])

  const onNav = (nav: 'all' | 'fav' | 'health' | 'sync' | 'about') => {
    if (nav === 'health') return setView('health')
    if (nav === 'sync') return setView('sync')
    if (nav === 'about') return setView('about')
    setView('vault')
    setFilter(nav === 'fav' ? 'fav' : 'all')
    setTag(null)
    setQuery('')
  }

  const genPassword = useCallback((opts: GenOptions) => api.generate(opts), [])
  const genPhrase = useCallback((opts: PhraseOptions) => api.passphrase(opts), [])

  /** 更换主密码：旧密码在 Rust 侧比对，成功后文件已整体重加密，刷新头部版本号即可 */
  const changePassword = async (oldPassword: string, newPassword: string) => {
    await api.changePassword(oldPassword, newPassword)
    const s = await api.status()
    setStatus(s)
    if (s.meta) setMeta(s.meta)
    // 换密码会换 salt 与文件密钥，Hello 材料从这一刻起必然解不开：
    // 直接删掉并说明，别让用户下次解锁时撞一句「材料失效」再自己找设置
    if (hello?.configured) {
      await api.helloDisable()
      await refreshHello()
      toast(t("主密码已更换 · Windows Hello 需重新开启"))
    } else {
      toast(t("主密码已更换 · 旧密码即刻失效"))
    }
  }

  /** 顶栏一键换主题：主题是即时偏好，不需要打开设置也能切换 */
  const toggleTheme = () => {
    const next: ThemeId = theme === 'eye' ? 'dark' : 'eye'
    setTheme(next)
    writeTheme(next)
    toast(next === 'eye' ? t("已切换到护眼主题") : t("已切换到深色主题"))
  }

  const listBackups = useCallback(() => api.listBackups(), [])

  /** 回滚历史版本后必须重新解锁：回滚后的文件可能属于换密码之前的那一版 */
  const restoreBackup = async (name: string) => {
    await api.restoreBackup(name)
    await lockApp()
    // 回滚后的文件 salt 很可能和当前 Hello 材料不一致，保险起见重新读一次状态
    void refreshHello()
    toast(t("已回滚到历史版本 · 请用对应主密码重新解锁"))
  }

  const vaultName = (status?.path.split(/[\\/]/).pop() || 'personal.vault').replace(/\.vault$/, '.vault')

  return (
    <div className="app-window">
      <div className="titlebar" data-tauri-drag-region>
        <div className="tb-brand" data-tauri-drag-region>
          <span className="tb-logo">
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <path d="M12 2 4 6v6c0 5 3.4 8.6 8 10 4.6-1.4 8-5 8-10V6l-8-4z" />
            </svg>
          </span>
          <span className="tb-title" data-tauri-drag-region>
            <b>Vaultine</b> · {vaultName}
          </span>
        </div>
        <div className="tb-spacer" data-tauri-drag-region />
        <div className="badge">
          <span className="dot" />
          <span>{isDesktop ? t("本地优先 · 已端侧加密") : t("演示模式 · 内存数据")}</span>
        </div>
        <div className="badge hide-mobile" style={{ borderColor: 'rgba(108,140,255,.28)', background: 'rgba(108,140,255,.10)', color: '#93a8ff' }}>
          <span className="dot" />
          <span>{meta ? `rev ${meta.revision} · Argon2id` : 'ChaCha20-Poly1305'}</span>
        </div>
        <div className="tb-lock" onClick={lockApp} title={t("锁定保险库")}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round">
            <rect x="4" y="10" width="16" height="10" rx="2.5" />
            <path d="M8 10V7a4 4 0 0 1 8 0v3" />
          </svg>
        </div>
        <WindowControls />
      </div>

      {/* 锁屏时整棵主界面不渲染：锁屏是不透明覆盖层，看不见；但启动时省掉侧栏、列表、
          详情面板的一次挂载与布局，首帧能明显提前。解锁后才建这棵树。 */}
      {!locked && (
      <div className="shell">
        <Sidebar
          view={view}
          filter={filter}
          tag={tag}
          counts={{ all: entries.length, fav: entries.filter((e) => e.favorite).length, score: report?.score ?? 0 }}
          tags={tagBuckets}
          vaultName={vaultName}
          vaultPath={meta?.path ?? status?.path ?? '—'}
          lastSync={meta ? t("本地 · 第 {0} 版", [meta.revision]) : t("尚未解锁")}
          onNav={onNav}
          onTag={(next) => {
            setTag(next)
            setView('vault')
            setQuery('')
          }}
          onLock={lockApp}
        />

        <main className="main">
          <Topbar
            query={query}
            onQuery={setQuery}
            onNew={newEntry}
            onGen={() => setGenOpen(true)}
            onSettings={() => {
              setSettingsOpen(true)
              void refreshHello()
            }}
            onPortability={() => setPortabilityOpen(true)}
            theme={theme}
            onToggleTheme={toggleTheme}
            desktop={isDesktop}
          />

          {view === 'vault' && (
            <div className="workspace">
              <EntryList title={listTitle} entries={filtered} activeId={activeId} onSelect={selectEntry} />
              <DetailPanel
                entry={detail}
                isNew={isNew}
                totp={totp}
                onClose={() => {
                  setDetail(null)
                  setIsNew(false)
                  setActiveId(null)
                }}
                onCopy={copy}
                onSave={saveEntry}
                onDelete={deleteEntry}
                onToggleFav={toggleFav}
                onGenerate={() => setGenOpen(true)}
              />
            </div>
          )}

          {view === 'health' && (
            <HealthView
              report={report}
              onFix={(id) => {
                setView('vault')
                selectEntry(id)
              }}
            />
          )}

          {view === 'sync' && <SyncView onToast={toast} />}

          {view === 'about' && (
            <AboutView status={status} meta={meta} desktop={isDesktop} onToast={toast} />
          )}
        </main>
      </div>
      )}

      {genOpen && (
        <GenModal
          open={genOpen}
          onClose={() => setGenOpen(false)}
          generate={genPassword}
          generatePhrase={genPhrase}
          onUse={(pwd) => {
            copy(pwd, t("密码已复制，粘贴到条目即可"))
            setDetail((d) => (d ? { ...d, password: pwd } : d))
          }}
        />
      )}

      {settingsOpen && (
        <SettingsModal
          open={settingsOpen}
          desktop={isDesktop}
          revision={meta?.revision ?? null}
          vaultPath={meta?.path ?? status?.path ?? ''}
          onClose={() => setSettingsOpen(false)}
          onSubmit={changePassword}
          listBackups={listBackups}
          onRestore={restoreBackup}
          hello={hello}
          onHelloEnable={helloEnable}
          onHelloDisable={helloDisable}
          hotkey={readHotkey()}
          onApplyHotkey={applyHotkey}
        />
      )}

      {portabilityOpen && (
        <PortabilityModal
          open={portabilityOpen}
          desktop={isDesktop}
          count={entries.length}
          onClose={() => setPortabilityOpen(false)}
          onToast={toast}
          onImported={refresh}
        />
      )}

      <BridgeSaveModal request={bridgeSave} onDecide={decideBridgeSave} />

      {locked && (
        <LockScreen
          exists={!!status?.exists}
          vaultPath={status?.path ?? 'personal.vault'}
          busy={busy}
          ready={!!status}
          error={authError}
          helloReady={!!status?.exists && !!hello?.configured && !!hello?.available}
          onUnlock={handleUnlock}
          onHelloUnlock={handleHelloUnlock}
          onCreate={handleCreate}
        />
      )}

      <div className={`toast ${toastMsg ? 'show' : ''}`}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round">
          <path d="m5 13 4 4L19 7" />
        </svg>
        <span>{toastMsg || t("已复制")}</span>
      </div>
    </div>
  )
}