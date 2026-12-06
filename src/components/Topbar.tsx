interface Props {
  query: string
  onQuery: (q: string) => void
  onNew: () => void
  onGen: () => void
  desktop: boolean
}

export default function Topbar({ query, onQuery, onNew, onGen, desktop }: Props) {
  return (
    <div className="topbar">
      <div className="search">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="#667386" strokeWidth="2" strokeLinecap="round">
          <circle cx="11" cy="11" r="7" />
          <path d="m20 20-3.2-3.2" />
        </svg>
        <input
          value={query}
          placeholder="搜索标题、账号、标签、URL…"
          autoComplete="off"
          onChange={(e) => onQuery(e.target.value)}
        />
        <span className="kbd">Ctrl K</span>
      </div>
      <div className="tb-actions">
        <div className="icon-btn" onClick={onGen} title="密码生成器">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="m4 20 3-1 11-11a2.8 2.8 0 0 0-4-4L3 15l-1 3 2 2z" />
            <path d="m14 6 4 4" />
          </svg>
        </div>
        <div className="icon-btn" title={desktop ? '导入 / 导出（二期）' : '演示模式下不可用'}>
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
            <path d="M12 3v11m0 0 4-4m-4 4-4-4" />
            <path d="M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" />
          </svg>
        </div>
        <button className="btn-primary" onClick={onNew}>
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="2.2" strokeLinecap="round">
            <path d="M12 5v14M5 12h14" />
          </svg>
          <span>新建条目</span>
        </button>
      </div>
    </div>
  )
}