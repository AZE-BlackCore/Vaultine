import { useEffect, useState } from 'react'
import { api } from '../api'

interface Props {
  open: boolean
  desktop: boolean
  count: number
  onClose: () => void
  onToast: (msg: string) => void
  onImported: () => Promise<void>
}

/** 本地时间的 `YYYYMMDD-HHmmss`，只用于默认文件名 */
function stamp(): string {
  const d = new Date()
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`
}

export default function PortabilityModal({ open, desktop, count, onClose, onToast, onImported }: Props) {
  const [format, setFormat] = useState<'csv' | 'json'>('csv')
  const [withSecrets, setWithSecrets] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [result, setResult] = useState<string | null>(null)

  useEffect(() => {
    if (!open) return
    setFormat('csv')
    setWithSecrets(false)
    setBusy(false)
    setError(null)
    setResult(null)
  }, [open])

  if (!open) return null

  const doExport = async () => {
    if (!desktop) {
      setError('演示模式没有真实数据可导出')
      return
    }
    setError(null)
    try {
      const { save } = await import('@tauri-apps/plugin-dialog')
      const path = await save({
        title: '导出保险库',
        defaultPath: `vaultine-${stamp()}.${format}`,
        filters: [{ name: format === 'csv' ? 'CSV 表格' : 'JSON', extensions: [format] }],
      })
      if (!path) return
      setBusy(true)
      const n = await api.exportEntries(format, withSecrets, path)
      onToast(`已导出 ${n} 条`)
      onClose()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const doImport = async () => {
    if (!desktop) {
      setError('演示模式不支持导入')
      return
    }
    setError(null)
    setResult(null)
    try {
      const { open: openFile } = await import('@tauri-apps/plugin-dialog')
      const picked = await openFile({
        title: '选择要导入的 CSV',
        multiple: false,
        directory: false,
        filters: [{ name: 'CSV 表格', extensions: ['csv', 'txt'] }],
      })
      if (!picked || Array.isArray(picked)) return
      setBusy(true)
      const [added, skipped] = await api.importCsv(picked)
      setResult(`新增 ${added} 条${skipped > 0 ? `，跳过 ${skipped} 条（标题与账号已存在）` : ''}`)
      await onImported()
      if (added > 0) onToast(`导入 ${added} 条`)
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="modal show" onClick={(e) => { if (e.target === e.currentTarget && !busy) onClose() }}>
      <div className="modal-card" style={{ width: 460, maxHeight: '84vh', overflowY: 'auto' }}>
        <div className="modal-head">
          <h3>导入 / 导出</h3>
          <div className="close-x" onClick={() => !busy && onClose()}>✕</div>
        </div>

        <div className="set-block">
          <div className="set-label">
            <span>导出</span>
            <span className="set-rev">{count} 条条目</span>
          </div>

          <div className="seg">
            <button className={`seg-btn ${format === 'csv' ? 'active' : ''}`} onClick={() => setFormat('csv')}>
              CSV
            </button>
            <button className={`seg-btn ${format === 'json' ? 'active' : ''}`} onClick={() => setFormat('json')}>
              JSON
            </button>
          </div>

          <div className="set-row" style={{ marginTop: 12 }}>
            <span className="k">包含密码</span>
            <div className="set-switch-line">
              <div className={`switch ${withSecrets ? 'on' : ''}`} onClick={() => setWithSecrets((v) => !v)} />
              <span className="set-hint" style={{ flex: 1 }}>
                {withSecrets
                  ? '导出的文件是明文：密码与 TOTP 密钥都在里面'
                  : '不含密码与 TOTP，只导出标题、账号、网址、备注、标签'}
              </span>
            </div>
          </div>

          {withSecrets && (
            <p className="set-warn">
              任何拿到这份文件的人都能看到全部密码。导出后请尽快转移进别的密码管理器并删除原文件，
              不要留在下载目录或聊天工具里。
            </p>
          )}

          <div className="set-actions">
            <button className="lock-btn" style={{ flex: 1, marginTop: 0 }} disabled={busy || !desktop} onClick={doExport}>
              {busy ? '正在写入…' : '导出…'}
            </button>
          </div>
        </div>

        <div className="set-block set-block-sep">
          <div className="set-label">
            <span>导入</span>
            <span className="set-rev">CSV</span>
          </div>
          <p className="set-hint">
            支持本程序导出的 CSV，也认常见表头（<code>title</code> / 账号 / 密码 / 网址 / 备注 / 标签 等中英文字段，
            顺序随意）。标题与账号都相同的条目会跳过，重复导入同一份文件不会翻倍。
            KeePass <code>.kdbx</code> 属二期。
          </p>

          {result && <div className="set-ok">{result}</div>}

          <div className="set-actions">
            <button className="set-cancel" disabled={busy || !desktop} onClick={doImport}>
              {busy ? '处理中…' : '选择 CSV 文件…'}
            </button>
          </div>
        </div>

        {error && <div className="set-error" style={{ paddingLeft: 0 }}>{error}</div>}
        {!desktop && (
          <p className="set-hint" style={{ marginTop: 10 }}>
            演示模式（浏览器）没有文件系统权限，导入导出只在桌面端可用。
          </p>
        )}
      </div>
    </div>
  )
}