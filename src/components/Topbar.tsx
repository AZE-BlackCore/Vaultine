import { t } from '../i18n'
interface Props {
  query: string
  onQuery: (q: string) => void
  onNew: () => void
  onGen: () => void
  onSettings: () => void
  onPortability: () => void
  theme: 'dark' | 'eye'
  onToggleTheme: () => void
  desktop: boolean
}

export default function Topbar({
  query,
  onQuery,
  onNew,
  onGen,
  onSettings,
  onPortability,
  theme,
  onToggleTheme,
  desktop,
}: Props) {
  const eye = theme === 'eye'
  const themeTitle = eye ? t("当前护眼主题 · 点击切换到深色") : t("当前深色主题 · 点击切换到护眼")
  return (
    <div className="topbar">
      <div className="search">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#667386" strokeWidth="2" strokeLinecap="round">
          <circle cx="11" cy="11" r="7" />
          <path d="m20 20-3.2-3.2" />
        </svg>
        <input
          value={query}
          placeholder={t("搜索标题、账号、标签、URL…")}
          autoComplete="off"
          onChange={(e) => onQuery(e.target.value)}
        />
        <span className="kbd">Ctrl K</span>
      </div>
      <div className="tb-actions">
        <div className="icon-btn" onClick={onGen} title={t("密码生成器")}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="m4 20 3-1 11-11a2.8 2.8 0 0 0-4-4L3 15l-1 3 2 2z" />
            <path d="m14 6 4 4" />
          </svg>
        </div>
        <div
          className={`icon-btn theme-btn ${theme}`}
          onClick={onToggleTheme}
          title={themeTitle}
          role="button"
          aria-label={themeTitle}
          aria-pressed={eye}
        >
          {eye ? (
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d="M20.5 14.2A8.5 8.5 0 0 1 9.8 3.5 8.5 8.5 0 1 0 10.7 20.5a8.5 8.5 0 0 0 9.8-6.3z" />
            </svg>
          ) : (
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
              <circle cx="12" cy="12" r="4" />
              <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
            </svg>
          )}
        </div>
        <div className="icon-btn" onClick={onSettings} title={t("安全设置 · 更换主密码")}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <circle cx="12" cy="12" r="3.2" />
            <path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.11-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.1A1.7 1.7 0 0 0 4.6 8.9a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6h.08A1.7 1.7 0 0 0 10.1 3.04V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.4 9v.08a1.7 1.7 0 0 0 1.56 1.02H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
          </svg>
        </div>
        <div className="icon-btn" onClick={onPortability} title={desktop ? t("导入 / 导出") : t("导入 / 导出（需桌面端）")}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M12 3v11m0 0 4-4m-4 4-4-4" />
            <path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
          </svg>
        </div>
        <button className="btn-primary" onClick={onNew}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="2.2" strokeLinecap="round">
            <path d="M12 5v14M5 12h14" />
          </svg>
          <span>{t("新建条目")}</span>
        </button>
      </div>
    </div>
  )
}