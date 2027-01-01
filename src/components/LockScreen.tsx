import { useState } from 'react'
import { isDesktop } from '../api'
import { APP_VERSION } from '../version'
import { t } from '../i18n'

interface Props {
  exists: boolean
  vaultPath: string
  busy: boolean
  /** 启动后状态还没读回来：此时既不能说「解锁」也不能说「正在派生密钥」 */
  ready: boolean
  error: string | null
  /** 已为本库开启 Hello 且这台机器能用：才把按钮露出来 */
  helloReady: boolean
  onUnlock: (password: string) => void
  onHelloUnlock: () => void
  onCreate: (password: string) => void
}

export default function LockScreen({
  exists,
  vaultPath,
  busy,
  ready,
  error,
  helloReady,
  onUnlock,
  onHelloUnlock,
  onCreate,
}: Props) {
  const [password, setPassword] = useState('')
  const [visible, setVisible] = useState(false)

  const fileName = vaultPath.split(/[\\/]/).pop() || 'personal.vault'

  const submit = () => {
    if (busy || password.length === 0) return
    if (exists) onUnlock(password)
    else onCreate(password)
  }

  return (
    <div className="lock">
      <div className="lock-logo">
        <svg width="30" height="30" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
          <path d="M12 2 4 6v6c0 5 3.4 8.6 8 10 4.6-1.4 8-5 8-10V6l-8-4z" />
          <circle cx="12" cy="11" r="2.2" />
          <path d="M12 13.2V16" />
        </svg>
      </div>
      <h1>Vaultine</h1>
      <div className="sub">{t("本地优先的密码保险库")}</div>

      <div className="lock-card">
        <div className="vault-pick">
          <div className="vault-logo" style={{ width: 26, height: 26, flex: '0 0 26px', borderRadius: 8 }}>
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="2.2" strokeLinecap="round">
              <rect x="4" y="10" width="16" height="10" rx="2.5" />
              <path d="M8 10V7a4 4 0 0 1 8 0v3" />
            </svg>
          </div>
          <div className="vault-meta">
            <span className="vault-name" style={{ fontSize: 12 }}>{fileName}</span>
            <span className="vault-path">Argon2id · ChaCha20-Poly1305</span>
          </div>
          <span className="chev">{isDesktop ? '▾' : t("演示")}</span>
        </div>

        <div className="pw-wrap">
          <input
            type={visible ? 'text' : 'password'}
            placeholder={exists ? t("输入主密码解锁") : t("设置主密码（至少 8 位）")}
            autoComplete="off"
            /* 锁屏是「一进来就打字」的界面：热键唤出和启动都直接落在这一格，省一次 Tab */
            autoFocus
            value={password}
            disabled={busy}
            onChange={(e) => setPassword(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') submit()
            }}
          />
          <div className="eye" style={{ color: visible ? 'var(--accent)' : undefined }} onClick={() => setVisible((v) => !v)}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
              <path d="M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6-10-6-10-6z" />
              <circle cx="12" cy="12" r="2.6" />
            </svg>
          </div>
        </div>

        <button className="lock-btn" onClick={submit} disabled={busy || !ready}>
          {!ready ? t("正在读取保险库…") : busy ? t("正在派生密钥…") : exists ? t("解锁") : t("创建保险库")}
        </button>
        {helloReady && (
          <button className="bio-btn" onClick={onHelloUnlock} disabled={busy || !ready}>
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round">
              <path d="M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z" />
              <path d="M5 11v1a7 7 0 0 0 14 0v-1M12 19v2" />
            </svg>
            <span>{t("使用 Windows Hello 解锁")}</span>
          </button>
        )}
        {error && (
          <div style={{ marginTop: 10, fontSize: 11.5, color: 'var(--red)', lineHeight: 1.6 }}>{error}</div>
        )}
      </div>

      <div className="lock-foot">
        <span>{t("数据仅存本机")}</span>
        <span className="sep" />
        <span>{t("无云端依赖")}</span>
        <span className="sep" />
        <span>{t("主密码永不离开设备")}</span>
        <span className="sep" />
        <span>v{APP_VERSION}</span>
      </div>
    </div>
  )
}