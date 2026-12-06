import { useCallback, useEffect, useState } from 'react'
import { api, isDesktop } from '../api'
import { relTime } from '../format'
import type { SyncOutcome, SyncStatus } from '../types'

interface Props {
  onToast: (msg: string) => void
}

type Busy = null | 'test' | 'save' | 'sync' | 'disconnect'

const emptyForm = {
  base_url: '',
  username: '',
  password: '',
  remote_path: 'personal.vault',
  allow_insecure: false,
}

/**
 * 同步页。
 *
 * 这里刻意不做「自动同步」的开关：定时同步要在后台持有凭据、还要处理「锁定时被远端覆盖」
 * 这种边界，做半截比不做更危险。当前只提供手动同步，并在界面上如实说明。
 */
export default function SyncView({ onToast }: Props) {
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
      onToast('同步配置已保存')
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
      if (o.action === 'uploaded') onToast('已上传到远端')
      else if (o.action === 'downloaded') onToast('已从远端下载，旧库留在历史版本')
      else if (o.action === 'up_to_date') onToast('两边一致，无需同步')
    } catch (e) {
      setErr(String(e))
      await load()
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
      onToast('已断开同步，远端文件保持原样未动')
    } catch (e) {
      setErr(String(e))
    } finally {
      setBusy(null)
    }
  }

  if (!isDesktop) {
    return (
      <div className="view show">
        <div className="page-title">同步</div>
        <div className="page-sub">演示模式没有同步：加密与网络都在桌面端完成</div>
      </div>
    )
  }

  const configured = status?.configured && !editing
  const conflict = outcome?.action === 'conflict'

  return (
    <div className="view show">
      <div className="page-title">同步</div>
      <div className="page-sub">
        只上传加密后的 <code>.vault</code> 文件：服务端拿到的和磁盘上完全一样，没有主密码就是一堆随机数据
      </div>

      {conflict && outcome && (
        <div className="card sync-conflict">
          <div className="sync-conflict-title">需要你决定方向</div>
          <p>{outcome.reason}</p>
          <div className="sync-actions">
            <button className="btn-primary" disabled={busy !== null} onClick={() => void runSync('upload')}>
              以本地为准，覆盖远端
            </button>
            <button className="ghost-btn" disabled={busy !== null} onClick={() => void runSync('download')}>
              以远端为准，覆盖本地
            </button>
          </div>
          <p className="sync-note">
            覆盖本地前会自动留一份历史版本；覆盖远端的那一版就此消失，无法从本软恢复。
          </p>
        </div>
      )}

      {configured && status ? (
        <>
          <div className="card" style={{ marginBottom: 16 }}>
            <div className="sec-label" style={{ marginBottom: 12 }}>
              WebDAV
              <span className={status.https ? 'sync-badge ok' : 'sync-badge warn'}>
                {status.https ? 'HTTPS' : '明文 HTTP'}
              </span>
            </div>
            <div className="sync-row">
              <span className="k">目录</span>
              <span className="v mono">{status.base_url}</span>
            </div>
            <div className="sync-row">
              <span className="k">账号</span>
              <span className="v">
                {status.username}
                <span className="sync-dim">{status.has_password ? ' · 密码已保存' : ' · 未保存密码'}</span>
              </span>
            </div>
            <div className="sync-row">
              <span className="k">远端文件</span>
              <span className="v mono">{status.remote_path}</span>
            </div>
            <div className="sync-row">
              <span className="k">上次同步</span>
              <span className="v">
                {status.last_synced_at ? relTime(status.last_synced_at) : <span className="sync-dim">从未同步</span>}
                {status.local_revision !== null && (
                  <span className="sync-dim"> · 本地第 {status.local_revision} 版</span>
                )}
              </span>
            </div>
            {status.last_sync_remote && (
              <div className="sync-row">
                <span className="k">远端记录</span>
                <span className="v mono sync-dim">
                  {status.last_sync_remote.len} B
                  {status.last_sync_remote.etag ? ` · ${status.last_sync_remote.etag.slice(0, 12)}` : ''}
                </span>
              </div>
            )}

            <div className="sync-actions">
              <button className="btn-primary" disabled={busy !== null} onClick={() => void runSync('auto')}>
                {busy === 'sync' ? '同步中…' : '立即同步'}
              </button>
              <button className="ghost-btn" disabled={busy !== null} onClick={startEdit}>
                修改配置
              </button>
              <button className="ghost-btn" disabled={busy !== null} onClick={() => void onDisconnect()}>
                断开
              </button>
            </div>
          </div>

          <div className="card">
            <div className="sec-label" style={{ marginBottom: 10 }}>怎么同步的</div>
            <p className="sync-note">
              整份文件对比，不做条目级合并。同步前先看两边的版本号与文件指纹：
              只有一边变就推/拉那一边；两边都变就停下来让你选方向，不会自动覆盖。
              另外「断开」只删本机配置，不会删远端文件。
            </p>
            <p className="sync-note">
              界面暂不提供定时自动同步：后台同步要在锁定时也能跑，还要处理「解锁着的时候被远端覆盖」，
              做半截比不做更危险。需要时点一下「立即同步」。
            </p>
          </div>
        </>
      ) : (
        <div className="card">
          <div className="sec-label" style={{ marginBottom: 12 }}>
            {status?.configured ? '修改 WebDAV 配置' : '配置 WebDAV'}
          </div>

          <div className="sync-form">
            <label>
              <span>目录地址</span>
              <input
                value={form.base_url}
                placeholder="https://dav.jianguoyun.com/dav/Vaultine"
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, base_url: e.target.value })}
              />
            </label>
            <label>
              <span>用户名</span>
              <input
                value={form.username}
                placeholder="通常是邮箱"
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, username: e.target.value })}
              />
            </label>
            <label>
              <span>应用密码</span>
              <input
                type="password"
                value={form.password}
                placeholder={status?.has_password ? '已保存，留空表示不修改' : '坚果云这类服务要单独生成应用密码'}
                disabled={busy !== null}
                onChange={(e) => setForm({ ...form, password: e.target.value })}
              />
            </label>
            <label>
              <span>远端文件名</span>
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
                允许明文 HTTP
                <em>仅内网自建 DAV 才需要。开启后密码与文件在局域网里是明文传输。</em>
              </span>
            </div>
          </div>

          <div className="sync-actions">
            <button className="btn-primary" disabled={busy !== null} onClick={() => void onSave()}>
              {busy === 'save' ? '保存中…' : '保存并启用'}
            </button>
            <button className="ghost-btn" disabled={busy !== null} onClick={() => void onTest()}>
              {busy === 'test' ? '测试中…' : '测试连接'}
            </button>
            {status?.configured && (
              <button className="ghost-btn" disabled={busy !== null} onClick={() => setEditing(false)}>
                取消
              </button>
            )}
          </div>

          <p className="sync-note">
            密码用 Windows DPAPI 加密后存在本机，绑定当前用户；换 Windows 账号或把配置拷到别的机器都解不开。
          </p>
        </div>
      )}

      {err && <div className="sync-error">{err}</div>}
      {!err && status?.last_error && !conflict && <div className="sync-warn">{status.last_error}</div>}
    </div>
  )
}