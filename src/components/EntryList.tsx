import type { EntryPreview } from '../types'
import { avatarStyle, relTime } from '../format'
import { t } from '../i18n'

interface Props {
  title: string
  entries: EntryPreview[]
  activeId: string | null
  onSelect: (id: string) => void
}

function StrengthBars({ level }: { level: number }) {
  return (
    <div className={`strength s${level}`}>
      <i />
      <i />
      <i />
      <i />
    </div>
  )
}

export default function EntryList({ title, entries, activeId, onSelect }: Props) {
  return (
    <div className="list-col">
      <div className="list-head">
        <h2>
          <span>{title}</span>
          <em>{entries.length} {t("项")}</em>
        </h2>
        <div className="sort">
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round">
            <path d="M4 6h16M6 12h12M9 18h6" />
          </svg>
          <span>{t("最近修改")}</span>
        </div>
      </div>
      <div className="scroller">
        {entries.length === 0 && <div className="empty">{t("没有匹配的条目")}</div>}
        {entries.map((e) => {
          const av = avatarStyle(e.title)
          return (
            <div
              key={e.id}
              className={`entry ${e.id === activeId ? 'active' : ''}`}
              onClick={() => onSelect(e.id)}
            >
              <div className="avatar" style={{ background: av.background }}>{av.text}</div>
              <div className="e-main">
                <div className="e-title">
                  <span>{e.title}</span>
                  {e.favorite && <span className="star">★</span>}
                  {e.has_totp && <span className="totp-mini">2FA</span>}
                </div>
                <div className="e-sub">
                  {e.username} {e.url ? `· ${e.url}` : ''}
                </div>
                <div className="e-tags">
                  {e.tags.map((tg) => (
                    <span className="mini-tag" key={tg}>{tg}</span>
                  ))}
                </div>
              </div>
              <div className="e-right">
                <StrengthBars level={e.strength} />
                <span className="time">{relTime(e.updated_at)}</span>
              </div>
            </div>
          )
        })}
      </div>
    </div>
  )
}