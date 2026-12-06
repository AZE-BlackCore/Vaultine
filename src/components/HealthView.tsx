import type { HealthReport } from '../types'

interface Props {
  report: HealthReport | null
  onFix: (entryId: string) => void
}

const pct = (n: number, d: number) => `${Math.round((n / Math.max(1, d)) * 100)}%`

export default function HealthView({ report, onFix }: Props) {
  if (!report) {
    return (
      <div className="view show">
        <div className="page-title">密码健康</div>
        <div className="page-sub">解密后才会统计，正在读取…</div>
      </div>
    )
  }

  return (
    <div className="view show">
      <div className="page-title">密码健康</div>
      <div className="page-sub">全部检测在本地完成，密码明文不会离开这台设备</div>

      <div className="score-wrap">
        <div className="score-ring" style={{ background: `conic-gradient(var(--green) 0 ${report.score}%, #212a36 ${report.score}% 100%)` }}>
          <div className="score-inner">
            <b>{report.score}</b>
            <span>健康评分</span>
          </div>
        </div>
        <div className="score-desc">
          <h3>
            {report.issues.length === 0 ? '全部条目状态良好' : `还有 ${report.issues.length} 处风险需要处理`}
          </h3>
          <p>
            {report.total} 个条目中，弱密码 {report.weak} 个、重复使用 {report.reused} 个、
            超过一年未更新 {report.stale} 个。开启 TOTP 的条目占 {pct(report.totp_enabled, report.total)}。
          </p>
        </div>
      </div>

      <div className="grid-3">
        <div className="card">
          <div className="card-label">弱密码</div>
          <div className="card-value" style={{ color: 'var(--red)' }}>
            {report.weak} <small>个</small>
          </div>
        </div>
        <div className="card">
          <div className="card-label">重复使用</div>
          <div className="card-value" style={{ color: 'var(--amber)' }}>
            {report.reused} <small>个</small>
          </div>
        </div>
        <div className="card">
          <div className="card-label">超过一年未更新</div>
          <div className="card-value" style={{ color: '#93a8ff' }}>
            {report.stale} <small>个</small>
          </div>
        </div>
      </div>

      <div className="two-col">
        <div className="card">
          <div className="sec-label" style={{ marginBottom: 12 }}>
            需要处理<span style={{ color: 'var(--text-3)' }}>按风险排序</span>
          </div>
          {report.issues.length === 0 && <div className="empty" style={{ padding: '30px 0' }}>暂无风险项</div>}
          {report.issues.map((issue, i) => (
            <div className="issue" key={`${issue.entry_id}-${i}`}>
              <div className={`issue-ico ${issue.level === 'high' ? 'bad' : 'warn'}`}>
                {issue.level === 'high' ? '!' : '⏱'}
              </div>
              <div className="issue-txt">
                <b>{issue.title}</b>
                <span>{issue.reason}</span>
              </div>
              <button className="issue-btn" onClick={() => onFix(issue.entry_id)}>
                {issue.level === 'high' ? '修改' : '轮换'}
              </button>
            </div>
          ))}
        </div>

        <div className="card">
          <div className="sec-label" style={{ marginBottom: 12 }}>分布</div>
          <div className="row-line">
            <span>启用 TOTP 双因子</span>
            <b style={{ color: 'var(--text)' }}>{report.totp_enabled} / {report.total}</b>
          </div>
          <div className="row-line">
            <span>平均密码长度</span>
            <b style={{ color: 'var(--text)' }}>{report.avg_length} 位</b>
          </div>
          <div className="row-line">
            <span>弱密码占比</span>
            <b style={{ color: 'var(--text)' }}>{pct(report.weak, report.total)}</b>
          </div>
          <div className="row-line">
            <span>重复使用占比</span>
            <b style={{ color: 'var(--text)' }}>{pct(report.reused, report.total)}</b>
          </div>
          <div className="row-line">
            <span>本地泄露比对库</span>
            <b style={{ color: 'var(--green)' }}>内置常见口令表</b>
          </div>
        </div>
      </div>
    </div>
  )
}