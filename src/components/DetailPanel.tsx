import { useEffect, useState } from 'react'
import type { Entry, TotpCode } from '../types'
import { avatarStyle, relTime, strengthLabel } from '../format'
import { localeTag, t } from '../i18n'

interface Props {
  entry: Entry | null
  totp: TotpCode | null
  isNew: boolean
  onClose: () => void
  onCopy: (text: string, msg: string, secret?: boolean) => void
  onSave: (entry: Entry) => Promise<void>
  onDelete: (id: string) => Promise<void>
  onToggleFav: (id: string) => Promise<void>
  onGenerate: () => void
}

const emptyEntry = (): Entry => ({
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
  created_at: Math.floor(Date.now() / 1000),
  updated_at: Math.floor(Date.now() / 1000),
  revision: 1,
})

export default function DetailPanel(props: Props) {
  const { entry, totp, isNew, onClose, onCopy, onSave, onDelete, onToggleFav, onGenerate } = props
  const [editing, setEditing] = useState(isNew)
  const [form, setForm] = useState<Entry>(entry ?? emptyEntry())
  const [reveal, setReveal] = useState(false)
  const [busy, setBusy] = useState(false)
  /** 历史密码默认收起：它是「需要时能查」，不是「一打开就摆一排旧口令」 */
  const [histOpen, setHistOpen] = useState(false)
  const [showOld, setShowOld] = useState(false)

  useEffect(() => {
    setForm(entry ?? emptyEntry())
    setEditing(isNew)
    setReveal(false)
    setHistOpen(false)
    setShowOld(false)
  }, [entry, isNew])

  if (!entry && !isNew) return <aside className="detail" />

  const patch = (p: Partial<Entry>) => setForm((f) => ({ ...f, ...p }))
  const av = avatarStyle(form.title || t("新条目"))

  const submit = async () => {
    setBusy(true)
    try {
      await onSave(form)
      setEditing(false)
    } finally {
      setBusy(false)
    }
  }

  const inputStyle: React.CSSProperties = {
    flex: 1,
    background: 'transparent',
    border: 'none',
    outline: 'none',
    color: 'var(--text)',
    fontSize: 12.5,
    fontFamily: 'inherit',
    minWidth: 0,
  }

  return (
    <aside className={`detail ${isNew || entry ? 'open' : ''}`}>
      <div className="d-hero">
        <div className="d-top">
          <button className="d-back" onClick={onClose} aria-label={t("返回")}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round">
              <path d="m15 5-7 7 7 7" />
            </svg>
          </button>
          <div className="d-avatar" style={{ background: av.background }}>{av.text}</div>
          <div style={{ flex: 1, minWidth: 0 }}>
            {editing ? (
              <input
                value={form.title}
                onChange={(e) => patch({ title: e.target.value })}
                placeholder={t("条目名称")}
                style={{ ...inputStyle, fontSize: 16, fontWeight: 650 }}
                autoFocus
              />
            ) : (
              <div className="d-name">{form.title || t("未命名条目")}</div>
            )}
            <div className="d-url">{form.url || t("未填写网址")}</div>
            <div className="d-badges">
              {form.tags.map((tg) => (
                <span className="mini-tag" key={tg}>{tg}</span>
              ))}
              <span
                className="mini-tag"
                style={{
                  color: form.password.length >= 14 ? '#5bd8a4' : '#f0576b',
                  borderColor: 'transparent',
                  background: 'transparent',
                  paddingLeft: 0,
                }}
              >
                {form.password.length >= 14 ? t("强密码") : t("待加强")}
              </span>
            </div>
          </div>
        </div>

        <div className="d-actions">
          {editing ? (
            <>
              <button className="solid" onClick={submit} disabled={busy}>
                {busy ? t("保存中…") : t("保存")}
              </button>
              <button onClick={() => (isNew ? onClose() : setEditing(false))}>{t("取消")}</button>
              <button style={{ flex: '0 0 36px' }} title={t("生成密码")} onClick={() => { onGenerate(); }}>
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
                  <path d="m4 20 3-1 11-11a2.8 2.8 0 0 0-4-4L3 15l-1 3 2 2z" />
                </svg>
              </button>
            </>
          ) : (
            <>
              <button className="solid" onClick={() => onCopy(form.username, t("账号已复制"))}>
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                  <rect x="9" y="9" width="11" height="11" rx="2" />
                  <path d="M5 15V6a2 2 0 0 1 2-2h8" />
                </svg>
                {t("账号")}</button>
              <button onClick={() => onCopy(form.password, t("密码已复制，60 秒后自动清除"), true)}>
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                  <rect x="4" y="10" width="16" height="10" rx="2.5" />
                  <path d="M8 10V7a4 4 0 0 1 8 0v3" />
                </svg>
                {t("复制密码")}</button>
              <button style={{ flex: '0 0 36px' }} title={t("编辑")} onClick={() => setEditing(true)}>
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round">
                  <path d="m4 20 3-1 11-11a2.8 2.8 0 0 0-4-4L3 15l-1 3 2 2z" />
                </svg>
              </button>
            </>
          )}
        </div>
      </div>

      <div className="d-section">
        <div className="sec-label">{t("凭据")}</div>
        {editing ? (
          <>
            <div className="field">
              <span className="k">{t("用户名")}</span>
              <input style={inputStyle} value={form.username} onChange={(e) => patch({ username: e.target.value })} placeholder={t("账号 / 邮箱")} />
            </div>
            <div className="field">
              <span className="k">{t("密码")}</span>
              <input style={inputStyle} value={form.password} onChange={(e) => patch({ password: e.target.value })} placeholder={t("密码")} />
            </div>
            <div className="field">
              <span className="k">{t("网址")}</span>
              <input style={inputStyle} value={form.url} onChange={(e) => patch({ url: e.target.value })} placeholder="example.com" />
            </div>
            <div className="field">
              <span className="k">TOTP</span>
              <input
                style={inputStyle}
                value={form.totp_secret ?? ''}
                onChange={(e) => patch({ totp_secret: e.target.value || null })}
                placeholder={t("Base32 密钥（可留空）")}
              />
            </div>
          </>
        ) : (
          <>
            <div className="field">
              <span className="k">{t("用户名")}</span>
              <span className="v">{form.username || '—'}</span>
              <button className="f-btn" onClick={() => onCopy(form.username, t("账号已复制"))}>
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                  <rect x="9" y="9" width="11" height="11" rx="2" />
                  <path d="M5 15V6a2 2 0 0 1 2-2h8" />
                </svg>
              </button>
            </div>
            <div className="field">
              <span className="k">{t("密码")}</span>
              <span className={`v mono ${reveal ? '' : 'masked'}`}>{reveal ? form.password : '••••••••••••••'}</span>
              <button className="f-btn" onClick={() => setReveal((v) => !v)} title={t("显示 / 隐藏")}>
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round">
                  <path d="M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6-10-6-10-6z" />
                  <circle cx="12" cy="12" r="2.4" />
                </svg>
              </button>
              <button className="f-btn" onClick={() => onCopy(form.password, t("密码已复制，60 秒后自动清除"), true)}>
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                  <rect x="9" y="9" width="11" height="11" rx="2" />
                  <path d="M5 15V6a2 2 0 0 1 2-2h8" />
                </svg>
              </button>
            </div>
            {totp && (
              <div className="totp-card" style={{ marginTop: 10 }}>
                <div style={{ flex: 1 }}>
                  <div style={{ fontSize: 10, color: '#9aa6b8', letterSpacing: '.1em', marginBottom: 4 }}>{t("TOTP · 30 秒刷新")}</div>
                  <div className="totp-code">
                    {totp.code.slice(0, 3)} <span>{totp.code.slice(3)}</span>
                  </div>
                </div>
                <div
                  className="totp-ring"
                  style={{ background: `conic-gradient(var(--accent) ${(totp.remaining / 30) * 100}%, #232b38 0)` }}
                >
                  <b>{totp.remaining}</b>
                </div>
                <button className="f-btn" onClick={() => onCopy(totp.code, t("验证码已复制，60 秒后自动清除"), true)}>
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                    <rect x="9" y="9" width="11" height="11" rx="2" />
                    <path d="M5 15V6a2 2 0 0 1 2-2h8" />
                  </svg>
                </button>
              </div>
            )}
          </>
        )}
      </div>

      {!editing && (form.password_history?.length ?? 0) > 0 && (
        <div className="d-section">
          <div className="sec-label hist-head" onClick={() => setHistOpen((v) => !v)}>
            <span>{t("历史密码 ·")}{form.password_history!.length} {t("条")}</span>
            <span className="hist-caret">{histOpen ? t("收起") : t("展开")}</span>
          </div>
          {histOpen && (
            <>
              <p className="set-hint" style={{ marginTop: 2, marginBottom: 8 }}>
                {t("改密码时自动记下的旧口令，最多留 5 条。导出文件时不会带出去。")}</p>
              {form.password_history!.map((h, i) => (
                <div className="hist-pwd-row" key={`${h.changed_at}-${i}`}>
                  <span className="hist-time">{relTime(h.changed_at)}</span>
                  <span className={`v mono ${showOld ? '' : 'masked'}`}>{showOld ? h.password : '••••••••'}</span>
                  <button className="f-btn" title={t("显示 / 隐藏全部")} onClick={() => setShowOld((v) => !v)}>
                    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round">
                      <path d="M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6-10-6-10-6z" />
                      <circle cx="12" cy="12" r="2.4" />
                    </svg>
                  </button>
                  <button
                    className="f-btn"
                    title={t("复制这条旧密码")}
                    onClick={() => onCopy(h.password, t("旧密码已复制，60 秒后自动清除"), true)}
                  >
                    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
                      <rect x="9" y="9" width="11" height="11" rx="2" />
                      <path d="M5 15V6a2 2 0 0 1 2-2h8" />
                    </svg>
                  </button>
                </div>
              ))}
            </>
          )}
        </div>
      )}

      <div className="d-section">
        <div className="sec-label">{t("备注")}</div>
        {editing ? (
          <textarea
            value={form.note}
            onChange={(e) => patch({ note: e.target.value })}
            placeholder={t("备注、恢复码说明…")}
            style={{
              width: '100%',
              minHeight: 72,
              resize: 'vertical',
              background: '#141a24',
              border: '1px solid var(--line)',
              borderRadius: 9,
              color: 'var(--text)',
              fontSize: 12.5,
              lineHeight: 1.7,
              padding: '10px 12px',
              fontFamily: 'inherit',
              outline: 'none',
            }}
          />
        ) : (
          <div className="note-box">{form.note || t("（无备注）")}</div>
        )}
      </div>

      <div className="d-section">
        <div className="sec-label">{t("标签")}</div>
        {editing ? (
          <input
            style={{ ...inputStyle, background: '#141a24', border: '1px solid var(--line)', borderRadius: 9, padding: '9px 11px' }}
            value={form.tags.join(', ')}
            onChange={(e) => patch({ tags: e.target.value.split(/[,，\s]+/).filter(Boolean) })}
            placeholder={t("用逗号分隔，如：开发, 云服务")}
          />
        ) : (
          <div className="tag-list">
            {form.tags.map((tg) => (
              <span className="tag-chip active" key={tg}>{tg}</span>
            ))}
            <span className="tag-chip" onClick={() => setEditing(true)}>{t("＋ 添加")}</span>
          </div>
        )}
      </div>

      <div className="d-section">
        <div className="sec-label">{t("信息")}</div>
        <div className="kv-list">
          <div className="kv"><span>{t("创建时间")}</span><b>{new Date(form.created_at * 1000).toLocaleString(localeTag())}</b></div>
          <div className="kv"><span>{t("最后修改")}</span><b>{relTime(form.updated_at)}</b></div>
          <div className="kv"><span>{t("条目版本")}</span><b>v{form.revision}</b></div>
          <div className="kv"><span>{t("密码强度")}</span><b>{strengthLabel(form.password.length >= 14 ? 4 : form.password.length >= 10 ? 3 : 2)}</b></div>
          {!isNew && (
            <div className="kv">
              <span>{t("操作")}</span>
              <span style={{ display: 'flex', gap: 10 }}>
                <b style={{ cursor: 'pointer', color: 'var(--accent)' }} onClick={() => onToggleFav(form.id)}>
                  {form.favorite ? t("取消收藏") : t("收藏")}
                </b>
                <b
                  style={{ cursor: 'pointer', color: 'var(--red)' }}
                  onClick={() => {
                    if (confirm(t("确认删除「{0}」？该操作会写入本地快照。", [form.title]))) onDelete(form.id)
                  }}
                >
                  {t("删除")}</b>
              </span>
            </div>
          )}
        </div>
      </div>
    </aside>
  )
}