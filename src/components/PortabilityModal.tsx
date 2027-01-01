import { useEffect, useState } from 'react'
import { api } from '../api'
import { t } from '../i18n'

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
      setError(t("演示模式没有真实数据可导出"))
      return
    }
    setError(null)
    try {
      const { save } = await import('@tauri-apps/plugin-dialog')
      const path = await save({
        title: t("导出保险库"),
        defaultPath: `vaultine-${stamp()}.${format}`,
        filters: [{ name: format === 'csv' ? t("CSV 表格") : 'JSON', extensions: [format] }],
      })
      if (!path) return
      setBusy(true)
      const n = await api.exportEntries(format, withSecrets, path)
      onToast(t("已导出 {0} 条", [n]))
      onClose()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  const doImport = async () => {
    if (!desktop) {
      setError(t("演示模式不支持导入"))
      return
    }
    setError(null)
    setResult(null)
    try {
      const { open: openFile } = await import('@tauri-apps/plugin-dialog')
      const picked = await openFile({
        title: t("选择要导入的文件"),
        multiple: false,
        directory: false,
        filters: [{ name: t("密码表导出（JSON / CSV）"), extensions: ['json', 'csv', 'txt'] }],
      })
      if (!picked || Array.isArray(picked)) return
      setBusy(true)
      const report = await api.importFile(picked)
      const parts = [t("新增 {0} 条", [report.added])]
      parts.push(t("来源：{0}", [report.source]))
      if (report.skipped > 0) parts.push(t("跳过 {0} 条（标题与账号已存在）", [report.skipped]))
      if (report.dropped > 0) parts.push(t("另有 {0} 条是空条目", [report.dropped]))
      setResult(parts.join(t("，")))
      await onImported()
      if (report.added > 0) onToast(t("导入 {0} 条", [report.added]))
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="modal show" onClick={(e) => { if (e.target === e.currentTarget && !busy) onClose() }}>
      <div className="modal-card" style={{ width: 520, maxHeight: '84vh', overflowY: 'auto' }}>
        <div className="modal-head">
          <h3>{t("导入 / 导出")}</h3>
          <div className="close-x" onClick={() => !busy && onClose()}>✕</div>
        </div>

        <div className="set-block">
          <div className="set-label">
            <span>{t("导出")}</span>
            <span className="set-rev">{count} {t("条条目")}</span>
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
            <span className="k">{t("包含密码")}</span>
            <div className="set-switch-line">
              <div className={`switch ${withSecrets ? 'on' : ''}`} onClick={() => setWithSecrets((v) => !v)} />
              <span className="set-hint" style={{ flex: 1 }}>
                {withSecrets
                  ? t("导出的文件是明文：密码与 TOTP 密钥都在里面")
                  : t("不含密码与 TOTP，只导出标题、账号、网址、备注、标签")}
              </span>
            </div>
          </div>

          {withSecrets && (
            <p className="set-warn">
              {t("任何拿到这份文件的人都能看到全部密码。导出后请尽快转移进别的密码管理器并删除原文件， 不要留在下载目录或聊天工具里。")}</p>
          )}

          <div className="set-actions">
            <button className="lock-btn" style={{ flex: 1, marginTop: 0 }} disabled={busy || !desktop} onClick={doExport}>
              {busy ? t("正在写入…") : t("导出…")}
            </button>
          </div>
        </div>

        <div className="set-block set-block-sep">
          <div className="set-label">
            <span>{t("导入")}</span>
            <span className="set-rev">JSON / CSV</span>
          </div>
          <p className="set-hint">
            {t("格式按文件内容判断，不用管扩展名。认这几种：")}</p>
          <ul className="set-list">
            <li>
              <b>Bitwarden</b>{t("：")}<code>.json</code>{t("（不加密的那份）保真度最高，文件夹会变成标签， 多网址、TOTP 都能带过来；")}<code>.csv</code> {t("也能读，但只剩主要字段。")}</li>
            <li>
              <b>{t("本程序导出的 JSON")}</b>{t("：换电脑时最省事的一条路，连同标签与 TOTP 一起搬。")}</li>
            <li>
              <b>{t("通用 CSV")}</b>{t("：表头认中英文常见字段（标题 / 账号 / 密码 / 网址 / 备注 / 标签），顺序随意。")}</li>
          </ul>
          <p className="set-hint">
            {t("判重口径是「标题 + 账号」全等：重复导入同一份文件不会翻倍，也不会覆盖已有条目。 Bitwarden 里的卡片、身份与安全笔记会保留成条目（账号密码位按最接近的字段放，其余进备注）， 不会静默丢掉。加密导出（带密码保护的那份）读不了，导出时选未加密即可。 KeePass")}<code>.kdbx</code> {t("属二期。")}</p>

          <details className="set-details">
            <summary>{t("从 Bitwarden 导出怎么做")}</summary>
            <ol className="set-list set-list-num">
              <li>{t("登录 Bitwarden 网页版 → 右上角头像 →「账户设置」")}</li>
              <li>{t("进「导出」页，文件格式选")}<code>.json</code></li>
              <li>{t("点「导出保险库」，按提示输入主密码，文件就下到本机了")}</li>
              <li>{t("回到这里选那个文件；导完记得把下载目录里的明文删掉")}</li>
            </ol>
          </details>

          {result && <div className="set-ok">{result}</div>}

          <div className="set-actions">
            <button className="set-cancel" disabled={busy || !desktop} onClick={doImport}>
              {busy ? t("处理中…") : t("选择文件…")}
            </button>
          </div>
        </div>

        {error && <div className="set-error" style={{ paddingLeft: 0 }}>{error}</div>}
        {!desktop && (
          <p className="set-hint" style={{ marginTop: 10 }}>
            {t("演示模式（浏览器）没有文件系统权限，导入导出只在桌面端可用。")}</p>
        )}
      </div>
    </div>
  )
}