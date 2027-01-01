import { useCallback, useEffect, useState } from 'react'
import { api, isDesktop } from '../api'
import { relTime } from '../format'
import type { SyncOutcome, SyncStatus } from '../types'
import GitSyncView from './GitSyncView'
import { t } from '../i18n'

interface Props {
  onToast: (msg: string) => void
}

type Busy = null | 'test' | 'save' | 'sync' | 'disconnect' | 'auto'

const emptyForm = {
  base_url: '',
  username: '',
  password: '',
  remote_path: 'personal.vault',
  allow_insecure: false,
}

/** 与 Rust 侧 `AUTO_MINUTES_CHOICES` 一致：只给固定几档，别让人填 1 分钟打服务端 */
const autoChoices = (): { m: number; label: string }[] => [
  { m: 0, label: t('关闭（只手动）') },
  { m: 15, label: t('每 15 分钟') },
  { m: 30, label: t('每 30 分钟') },
  { m: 60, label: t('每 1 小时') },
]

/**
 * 同步页。
 *
 * 自动同步是后台线程在跑（Rust 侧 `start_auto_sync`），这里只负责开关与展示：
 * 定时器不依赖窗口是否可见，也不依赖前端定时器不被 WebView2 节流。
 */
export default function SyncView({ onToast }: Props) {
  const [tab, setTab] = useState<'webdav' | 'git'>('webdav')
  const [status, setStatus] = useState<SyncStatus | null>(null)
  const [editing, setEditing] = useState(false)
  const [form, setForm] = useState(emptyForm)
  const [busy, setBusy] = useState<Busy>(null)
  const [err, setErr] = useState('')
  const [outcome, setOutcome] = useState<SyncOutcome | null>(null)

  const load = useCallback(async () => {
    try {
      const s = await api.syncStatus()
      setStatus(s)
    } catch (e) {
      setErr(String(e))
    }
  }, [])

  useEffect(() => {
    void load()
  }, [load])

  /* 后台线程同步完会发事件：这一页开着的时候把状态刷一下，别让「上次同步」停在旧时间。
     冲突事件另外弹一句提示——那时页面可能根本没开着。 */
  useEffect(() => {
    if (!isDesktop) return
    let unlisten: Array<() => void> = []
    let gone = false
    void import('@tauri-apps/api/event')
      .then(({ listen }) =>
        Promise.all([
          listen<SyncOutcome>('sync-auto-done', (e) => {
            setOutcome(e.payload)
            void load()
          }),
          listen<string>('sync-auto-failed', (e) => {
            setErr(t("自动同步失败：{0}", [e.payload]))
            void load()
          }),
          listen<string>('sync-attention', (e) => {
            onToast(e.payload || t("自动同步遇到冲突，已暂停"))
            void load()
          }),
        ]),
      )
      .then((uns) => {
        if (gone) uns.forEach((un) => un())
        else unlisten = uns
      })
      .catch(() => {})
    return () => {
      gone = true
      unlisten.forEach((un) => un())
    }
  }, [load, onToast])

  const startEdit = () => {
    if (!status) return
    setForm({
      base_url: status.base_url,
      username: status.username,
      password: '',
      remote_path: status.remote_path,
      allow_insecure: status.allow_insecure,
    })
    setEditing(true)
    setErr('')
  }

  const payload = (pw: string | null) => ({
    enabled: true,
    base_url: form.base_url.trim(),
    username: form.username.trim(),
    remote_path: form.remote_path.trim() || 'personal.vault',
    allow_insecure: form.allow_insecure,
    password: pw,
  })

  const onTest = async () => {
    setBusy('test')
    setErr('')
    try {
      // 密码留空 = 测已保存的那个
      const msg = await api.syncTest(payload(form.password ? form.password : null))
      onToast(msg)
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  const onSave = async () => {
    setBusy('save')
    setErr('')
    try {
      const s = await api.syncSaveConfig(payload(form.password ? form.password : null))
      setStatus(s)
      setEditing(false)
      onToast(t("同步配置已保存"))
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  const runSync = async (direction: 'auto' | 'upload' | 'download') => {
    setBusy('sync')
    setErr('')
    try {
      const o = await api.syncNow(direction)
      setOutcome(o)
      await load()
      if (o.action === 'uploaded') onToast(t("已上传到远端"))
      else if (o.action === 'downloaded') onToast(t("已从远端下载，旧库留在历史版本"))
      else if (o.action === 'merged') onToast(o.reason)
      else if (o.action === 'up_to_date') onToast(t("两边一致，无需同步"))
    } catch (e) {
      setErr(String(e))
      await load()
    } finally {
      setBusy(null)
    }
  }

  const onSetAuto = async (minutes: number) => {
    setBusy('auto')
    setErr('')
    try {
      const s = await api.syncSetAuto(minutes)
      setStatus(s)
      if (minutes === 0) onToast(t("已改为只手动同步"))
      else onToast(t("已开启自动同步：每 {0} 分钟", [minutes]))
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  const onDisconnect = async () => {
    setBusy('disconnect')
    setErr('')
    try {
      const s = await api.syncDisconnect()
      setStatus(s)
      setEditing(false)
      setOutcome(null)
      setForm(emptyForm)
      onToast(t("已断开同步，远端文件保持原样未动"))
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  if (!isDesktop) {
    return (
      <div className="view show">
        <div className="page-title">{t("同步")}</div>
        <div className="page-sub">{t("演示模式没有同步：加密与网络都在桌面端完成")}</div>
      </div>
    )
  }

  const configured = status?.configured && !editing
  const conflict = outcome?.action === 'conflict'

  return (
    <div className="view show">
      <div className="page-title">{t("同步")}</div>
      <div className="page-sub">
        {t("只上传加密后的")}<code>.vault</code> {t("文件：远端拿到的和磁盘上完全一样，没有主密码就是一堆随机数据")}</div>

      <div className="gen-tabs" role="tablist" aria-label={t("同步方式")}>
        <button
          className={tab === 'webdav' ? 'gen-tab on' : 'gen-tab'}
          role="tab"
          aria-selected={tab === 'webdav'}
          onClick={() => setTab('webdav')}
        >
          {t("WebDAV / 坚果云")}</button>
        <button
          className={tab === 'git' ? 'gen-tab on' : 'gen-tab'}
          role="tab"
          aria-selected={tab === 'git'}
          onClick={() => setTab('git')}
        >
          {t("Git 仓库（GitCode / GitHub）")}</button>
      </div>

      {tab === 'git' ? (
        <GitSyncView onToast={onToast} />
      ) : (
        <>
      {conflict && outcome && (
        <div className="card sync-conflict">
          <div className="sync-conflict-title">{t("需要你决定方向")}</div>
          <p>{outcome.reason}</p>
          <div className="sync-actions">
            <button className="btn-primary" disabled={busy !== null} onClick={() => void runSync('upload')}>
              {t("以本地为准，覆盖远端")}</button>
            <button className="ghost-btn" disabled={busy !== null} onClick={() => void runSync('download')}>
              {t("以远端为准，覆盖本地")}</button>
          </div>
          <p className="sync-note">
            {t("覆盖本地前会自动留一份历史版本；覆盖远端的那一版就此消失，无法从本软恢复。")}</p>
        </div>
      )}

      {configured && status ? (
        <>
          <div className="card" style={{ marginBottom: 16 }}>
            <div className="sec-label" style={{ marginBottom: 12 }}>
              WebDAV
              <span className={status.https ? 'sync-badge ok' : 'sync-badge warn'}>
                {status.https ? 'HTTPS' : t("明文 HTTP")}
              </span>
            </div>
            <div className="sync-row">
              <span className="k">{t("目录")}</span>
              <span className="v mono">{status.base_url}</span>
            </div>
            <div className="sync-row">
              <span className="k">{t("账号")}</span>
              <span className="v">
                {status.username}
                <span className="sync-dim">{status.has_password ? t(" · 密码已保存") : t(" · 未保存密码")}</span>
              </span>
            </div>
            <div className="sync-row">
              <span className="k">{t("远端文件")}</span>
              <span className="v mono">{status.remote_path}</span>
            </div>
            <div className="sync-row">
              <span className="k">{t("上次同步")}</span>
              <span className="v">
                {status.last_synced_at ? relTime(status.last_synced_at) : <span className="sync-dim">{t("从未同步")}</span>}
                {status.local_revision !== null && (
                  <span className="sync-dim"> {t("· 本地第")}{status.local_revision} {t("版")}</span>
                )}
              </span>
            </div>
            {status.last_sync_remote && (
              <div className="sync-row">
                <span className="k">{t("远端记录")}</span>
                <span className="v mono sync-dim">
                  {status.last_sync_remote.len} B
                  {status.last_sync_remote.etag ? ` · ${status.last_sync_remote.etag.slice(0, 12)}` : ''}
                </span>
              </div>
            )}

            <div className="sync-row">
              <span className="k">{t("自动同步")}</span>
              <span className="v">
                <select
                  value={status.auto_minutes}
                  disabled={busy !== null}
                  onChange={(e) => void onSetAuto(Number(e.target.value))}
                  aria-label={t("自动同步间隔")}
                >
                  {autoChoices().map((c) => (
                    <option key={c.m} value={c.m}>
                      {c.label}
                    </option>
                  ))}
                </select>
                {status.auto_paused && <span className="sync-dim"> {t("· 因冲突已暂停，手动同步一次后恢复")}</span>}
              </span>
            </div>

            <div className="sync-actions">
              <button className="btn-primary" disabled={busy !== null} onClick={() => void runSync('auto')}>
                {busy === 'sync' ? t("同步中…") : t("立即同步")}
              </button>
              <button className="ghost-btn" disabled={busy !== null} onClick={startEdit}>
                {t("修改配置")}</button>
              <button className="ghost-btn" disabled={busy !== null} onClick={() => void onDisconnect()}>
                {t("断开")}</button>
            </div>
          </div>

          <div className="card">
            <div className="sec-label" style={{ marginBottom: 10 }}>{t("怎么同步的")}</div>
            <p className="sync-note">
              {t("整份文件对比，不做条目级合并。同步前先看两边的版本号与文件指纹： 只有一边变就推/拉那一边；两边都变就停下来让你选方向，不会自动覆盖。 另外「断开」只删本机配置，不会删远端文件。")}</p>
            <p className="sync-note">
              {t("自动同步由后台线程按间隔执行，程序退到托盘、锁屏或窗口最小化都照跑；它只搬密文， 所以锁着也能同步。撞上两边都改过的冲突会暂停并提示，等你手动选一次方向再继续。")}</p>
            <p className="sync-note">
              {t("自动同步只在程序运行时生效：开机自启关闭、程序完全退出期间改动不会上传， 下次启动后的第一个周期才补上。")}</p>
          </div>
        </>
      ) : (
        <div className="card">
          <div className="sec-label" style={{ marginBottom: 12 }}>
            {status?.configured ? t("修改 WebDAV 配置") : t("配置 WebDAV")}
          </div>

          <div className="sync-form">
            <label>
              <span>{t("目录地址")}</span>
              <input
                value={form.base_url}
                placeholder="https://dav.jianguoyun.com/dav/Vaultine"
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, base_url: e.target.value })}
              />
            </label>
            <label>
              <span>{t("用户名")}</span>
              <input
                value={form.username}
                placeholder={t("通常是邮箱")}
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, username: e.target.value })}
              />
            </label>
            <label>
              <span>{t("应用密码")}</span>
              <input
                type="password"
                value={form.password}
                placeholder={status?.has_password ? t("已保存，留空表示不修改") : t("坚果云这类服务要单独生成应用密码")}
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, password: e.target.value })}
              />
            </label>
            <label>
              <span>{t("远端文件名")}</span>
              <input
                value={form.remote_path}
                placeholder="personal.vault"
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, remote_path: e.target.value })}
              />
            </label>

            <div className="sync-check" onClick={() => setForm({ ...form, allow_insecure: !form.allow_insecure })}>
              <span className={form.allow_insecure ? 'box on' : 'box'} />
              <span>
                {t("允许明文 HTTP")}<em>{t("仅内网自建 DAV 才需要。开启后密码与文件在局域网里是明文传输。")}</em>
              </span>
            </div>
          </div>

          <div className="sync-actions">
            <button className="btn-primary" disabled={busy !== null} onClick={() => void onSave()}>
              {busy === 'save' ? t("保存中…") : t("保存并启用")}
            </button>
            <button className="ghost-btn" disabled={busy !== null} onClick={() => void onTest()}>
              {busy === 'test' ? t("测试中…") : t("测试连接")}
            </button>
            {status?.configured && (
              <button className="ghost-btn" disabled={busy !== null} onClick={() => setEditing(false)}>
                {t("取消")}</button>
            )}
          </div>

          <p className="sync-note">
            {t("密码用 Windows DPAPI 加密后存在本机，绑定当前用户；换 Windows 账号或把配置拷到别的机器都解不开。")}</p>
        </div>
      )}

      {err && <div className="sync-error">{err}</div>}
      {!err && status?.last_error && !conflict && <div className="sync-warn">{status.last_error}</div>}
        </>
      )}
    </div>
  )
}