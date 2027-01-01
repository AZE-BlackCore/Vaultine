import { t } from '../i18n'
interface Props {
  view: 'vault' | 'health' | 'sync' | 'about' | 'settings'
  filter: 'all' | 'fav'
  tag: string | null
  counts: { all: number; fav: number; score: number }
  /** 由条目实时聚合出来的标签及其条目数，不再写死 */
  tags: { name: string; count: number }[]
  vaultName: string
  vaultPath: string
  lastSync: string
  onNav: (nav: 'all' | 'fav' | 'health' | 'sync' | 'about' | 'settings') => void
  onTag: (tag: string | null) => void
  onLock: () => void
}

export default function Sidebar({
  view,
  filter,
  tag,
  counts,
  tags,
  vaultName,
  vaultPath,
  lastSync,
  onNav,
  onTag,
  onLock,
}: Props) {
  const activeOf = (key: 'all' | 'fav' | 'health' | 'sync' | 'about' | 'settings') => {
    if (key === 'health') return view === 'health'
    if (key === 'sync') return view === 'sync'
    if (key === 'about') return view === 'about'
    if (key === 'settings') return view === 'settings'
    return view === 'vault' && filter === key
  }

  return (
    <aside className="sidebar">
      <div className="vault-switch">
        <div className="vault-logo">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
            <path d="M12 2 4 6v6c0 5 3.4 8.6 8 10 4.6-1.4 8-5 8-10V6l-8-4z" />
            <circle cx="12" cy="11" r="2" />
            <path d="M12 13v3" />
          </svg>
        </div>
        <div className="vault-meta">
          <span className="vault-name">{vaultName}</span>
          <span className="vault-path">{vaultPath}</span>
        </div>
        <span className="chev">▾</span>
      </div>

      <div className="nav-wrap">
        <div className="nav">
          <div className={`nav-item ${activeOf('all') ? 'active' : ''}`} onClick={() => onNav('all')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
              <rect x="3" y="4" width="18" height="16" rx="2.5" />
              <path d="M3 10h18M8 15h5" />
            </svg>
            <span>{t("全部条目")}</span>
            <span className="count">{counts.all}</span>
          </div>
          <div className={`nav-item ${activeOf('fav') ? 'active' : ''}`} onClick={() => onNav('fav')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d="m12 3 2.9 5.9 6.6.9-4.8 4.6 1.2 6.5L12 17.8 6.1 20.9l1.2-6.5L2.5 9.8l6.6-.9L12 3z" />
            </svg>
            <span>{t("收藏")}</span>
            <span className="count">{counts.fav}</span>
          </div>
          <div className={`nav-item ${activeOf('health') ? 'active' : ''}`} onClick={() => onNav('health')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d="M3 12h4l2 6 4-14 2 8h6" />
            </svg>
            <span>{t("密码健康")}</span>
            <span className="count" style={{ color: '#f0b34a' }}>{counts.score}</span>
          </div>
          <div className={`nav-item ${activeOf('sync') ? 'active' : ''}`} onClick={() => onNav('sync')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <path d="M21 12a9 9 0 0 1-15.4 6.3M3 12a9 9 0 0 1 15.4-6.3" />
              <path d="M21 4v5h-5M3 20v-5h5" />
            </svg>
            <span>{t("同步")}</span>
            <span className="count">1</span>
          </div>
          <div className={`nav-item ${activeOf('about') ? 'active' : ''}`} onClick={() => onNav('about')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round">
              <circle cx="12" cy="12" r="9" />
              <path d="M12 16v-4M12 8h.01" />
            </svg>
            <span>{t("关于")}</span>
          </div>
          <div className={`nav-item ${activeOf('settings') ? 'active' : ''}`} onClick={() => onNav('settings')}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
              <circle cx="12" cy="12" r="3.2" />
              <path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.11-1.56 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.1A1.7 1.7 0 0 0 4.6 8.9a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6h.08A1.7 1.7 0 0 0 10.1 3.04V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.4 9v.08a1.7 1.7 0 0 0 1.56 1.02H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
            </svg>
            <span>{t("设置")}</span>
          </div>
        </div>
      </div>

      <div>
        <div className="nav-label">
          <span>{t("分类")}</span>
          {tags.length > 0 && <span className="nav-label-n">{tags.length}</span>}
        </div>
        <div className="tag-row">
          {tags.map((tg) => (
            <div
              key={tg.name}
              className={`tag-chip ${tag === tg.name ? 'active' : ''}`}
              title={t("{0} 个条目", [tg.count])}
              onClick={() => onTag(tag === tg.name ? null : tg.name)}
            >
              <span>{tg.name}</span>
              <em>{tg.count}</em>
            </div>
          ))}
          {tags.length === 0 && <div className="tag-empty">{t("条目里填的标签会出现在这里")}</div>}
        </div>
      </div>

      <div className="sidebar-foot">
        <div className="sync-state">
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
            <circle cx="12" cy="12" r="9" />
            <path d="m8 12 3 3 5-6" />
          </svg>
          <span>{lastSync}</span>
        </div>
        <button className="btn-lock" onClick={onLock}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round">
            <rect x="4" y="10" width="16" height="10" rx="2.5" />
            <path d="M8 10V7a4 4 0 0 1 8 0v3" />
          </svg>
          <span>{t("锁定保险库")}</span>
        </button>
      </div>
    </aside>
  )
}