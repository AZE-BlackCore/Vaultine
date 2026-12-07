import { useMemo, useState } from 'react'
import { api } from '../api'
import type { BreachReport, HealthEntry, HealthReport } from '../types'

interface Props {
  report: HealthReport | null
  onFix: (entryId: string) => void
}

const LEVEL_TEXT = ['空密码', '弱', '一般', '良好', '强']

const FLAG_TEXT: Record<string, string> = {
  common: '常见口令',
  weak: '强度不足',
  reused: '重复使用',
  similar: '近似复用',
  stale: '长期未改',
  http: '明文 HTTP',
}

const FILTERS: { key: string; text: string }[] = [
  { key: 'all', text: '全部' },
  { key: 'high', text: '高危' },
  { key: 'reused', text: '复用' },
  { key: 'similar', text: '近似' },
  { key: 'stale', text: '过期' },
  { key: 'http', text: '明文 HTTP' },
]

const pct = (n: number, d: number) => `${Math.round((n / Math.max(1, d)) * 100)}%`

/** 分数决定环的颜色：不靠颜色也能读懂，旁边还有文字结论 */
const ringColor = (score: number) =>
  score >= 85 ? 'var(--green)' : score >= 60 ? 'var(--amber)' : 'var(--red)'

function matchFilter(row: HealthEntry, filter: string): boolean {
  if (filter === 'all') return true
  if (filter === 'high') return row.strength <= 1 || row.flags.includes('reused')
  return row.flags.includes(filter)
}

export default function HealthView({ report, onFix }: Props) {
  const [filter, setFilter] = useState('all')
  const [breach, setBreach] = useState<BreachReport | null>(null)
  const [checking, setChecking] = useState(false)
  const [breachErr, setBreachErr] = useState<string | null>(null)

  const rows = useMemo(
    () => (report ? report.entries.filter((r) => matchFilter(r, filter)) : []),
    [report, filter],
  )

  if (!report) {
    return (
      <div className="view show">
        <div className="page-title">密码健康</div>
        <div className="page-sub">解密后才会统计，正在读取…</div>
      </div>
    )
  }

  const runBreach = async () => {
    if (checking) return
    setChecking(true)
    setBreachErr(null)
    try {
      setBreach(await api.breachCheck())
    } catch (e) {
      setBreachErr((e as { message?: string })?.message ?? String(e))
    } finally {
      setChecking(false)
    }
  }

  const risks = report.issues.length
  const badCount = report.entries.filter((e) => e.strength <= 1 || e.flags.includes('reused')).length

  return (
    <div className="view show">
      <div className="page-title">密码健康</div>
      <div className="page-sub">
        强度、复用、过期、明文 HTTP 全部在本机判定；仅「泄露比对」需要联网，且只发送摘要前 5 位
      </div>

      <div className="score-wrap">
        <div
          className="score-ring"
          style={{ background: `conic-gradient(${ringColor(report.score)} 0 ${report.score}%, #212a36 ${report.score}% 100%)` }}
        >
          <div className="score-inner">
            <b>{report.score}</b>
            <span>健康评分</span>
          </div>
        </div>
        <div className="score-desc">
          <h3>{badCount === 0 ? '没有发现高危问题' : `${badCount} 个条目存在高危问题`}</h3>
          <p>
            共 {report.total} 个条目：弱口令 {report.weak} 个、复用 {report.reused} 个、近似复用 {report.similar} 个、
            超过一年未更新 {report.stale} 个。平均 {report.avg_length} 位、约 {report.avg_bits} bit；
            启用 TOTP 的占 {pct(report.totp_enabled, report.total)}。
          </p>
          {risks > 0 && (
            <p style={{ marginTop: 6, color: 'var(--text-3)' }}>
              一共 {risks} 处待处理，下面的列表可以逐条跳过去改。
            </p>
          )}
        </div>
      </div>

      <div className="grid-3 four">
        <div className="card">
          <div className="card-label">弱口令（含常见口令）</div>
          <div className="card-value" style={{ color: 'var(--red)' }}>
            {report.weak} <small>个</small>
          </div>
        </div>
        <div className="card">
          <div className="card-label">重复 / 近似复用</div>
          <div className="card-value" style={{ color: 'var(--amber)' }}>
            {report.reused} <small>复用</small> {report.similar} <small>近似</small>
          </div>
        </div>
        <div className="card">
          <div className="card-label">超过一年未更新</div>
          <div className="card-value" style={{ color: '#93a8ff' }}>
            {report.stale} <small>个</small>
          </div>
        </div>
        <div className="card">
          <div className="card-label">明文 HTTP 站点</div>
          <div className="card-value" style={{ color: 'var(--text-2)' }}>
            {report.insecure_url} <small>个</small>
          </div>
        </div>
      </div>

      <div className="card" style={{ marginTop: 16 }}>
        <div className="sec-label" style={{ marginBottom: 10 }}>
          逐条检测
          <span style={{ color: 'var(--text-3)' }}>{rows.length} / {report.entries.length} 条</span>
        </div>

        <div className="chips">
          {FILTERS.map((f) => (
            <button
              key={f.key}
              className={`chip ${filter === f.key ? 'on' : ''}`}
              onClick={() => setFilter(f.key)}
            >
              {f.text}
            </button>
          ))}
        </div>

        {rows.length === 0 && <div className="empty" style={{ padding: '24px 0' }}>这个分类下没有条目</div>}

        {rows.map((row) => (
          <div className="hrow" key={row.id}>
            <div className="hname">
              <b>{row.title}</b>
              <span>
                {LEVEL_TEXT[row.strength] ?? '—'} · {row.bits} bit · {row.age_days} 天前改过
                {row.has_totp ? ' · 有 2FA' : ''}
              </span>
            </div>

            <div className="hbar" title={`${LEVEL_TEXT[row.strength]}（${row.bits} bit）`}>
              {[1, 2, 3, 4].map((i) => (
                <i
                  key={i}
                  className={i <= row.strength ? `on s${row.strength}` : ''}
                />
              ))}
            </div>

            <div className="htags">
              {row.flags.length === 0 && <span className="htag ok">无风险</span>}
              {row.flags.map((f) => (
                <span key={f} className={`htag ${f === 'common' || f === 'weak' || f === 'reused' ? 'bad' : 'warn'}`}>
                  {FLAG_TEXT[f] ?? f}
                </span>
              ))}
            </div>

            <button className="issue-btn" onClick={() => onFix(row.id)}>
              {row.flags.length === 0 ? '查看' : '去修改'}
            </button>
          </div>
        ))}
      </div>

      <div className="two-col" style={{ marginTop: 16 }}>
        <div className="card">
          <div className="sec-label" style={{ marginBottom: 10 }}>
            泄露比对
            <span style={{ color: 'var(--text-3)' }}>Have I Been Pwned</span>
          </div>
          <p className="set-hint">
            本地算 SHA-1，只把<b>前 5 位</b>发给泄露库，取回同前缀的几百条摘要自行比对。
            完整密码与完整摘要都不出本机，服务端也无法从 5 个字符反推任何密码。
          </p>

          <div className="set-actions" style={{ marginTop: 12 }}>
            <button className="lock-btn" style={{ flex: 1, marginTop: 0 }} disabled={checking} onClick={() => void runBreach()}>
              {checking ? '正在比对…' : breach ? '重新检查' : '检查是否出现在泄露库'}
            </button>
          </div>

          {breachErr && <div className="set-error" style={{ paddingLeft: 0 }}>检查失败：{breachErr}</div>}

          {breach && (
            <div style={{ marginTop: 12 }}>
              <div className="row-line">
                <span>已比对</span>
                <b>{breach.checked} 条{breach.skipped > 0 ? `（${breach.skipped} 条无密码已跳过）` : ''}</b>
              </div>
              {breach.hits.length === 0 ? (
                <div className="breach-ok">未在已公开的泄露数据集中发现这些密码</div>
              ) : (
                <>
                  <div className="breach-warn">{breach.hits.length} 条密码曾出现在泄露事件里，建议立刻更换</div>
                  {breach.hits.map((h) => (
                    <div className="hrow compact" key={h.entry_id}>
                      <div className="hname">
                        <b>{h.title}</b>
                        <span>已出现约 {h.count.toLocaleString()} 次</span>
                      </div>
                      <button className="issue-btn" onClick={() => onFix(h.entry_id)}>去修改</button>
                    </div>
                  ))}
                </>
              )}
            </div>
          )}
        </div>

        <div className="card">
          <div className="sec-label" style={{ marginBottom: 12 }}>检测口径</div>
          <div className="row-line">
            <span>强度估算</span>
            <b>长度 × 字符池，扣除键盘序列 / 重复 / 常见口令</b>
          </div>
          <div className="row-line">
            <span>常见口令</span>
            <b>内置字典 + 变形还原（P@ssw0rd 视同 password）</b>
          </div>
          <div className="row-line">
            <span>复用</span>
            <b>完全相同的密码，以及只差尾部的同根词干</b>
          </div>
          <div className="row-line">
            <span>过期</span>
            <b>超过 365 天没有改动过条目</b>
          </div>
          <div className="row-line">
            <span>明文 HTTP</span>
            <b>条目网址以 http:// 开头</b>
          </div>
          <p className="set-hint" style={{ marginTop: 12 }}>
            这些都是启发式判断：评分低说明「值得看一眼」，不是「已经被攻破」。
            真正的泄露与否，以泄露库比对结果为准。
          </p>
        </div>
      </div>
    </div>
  )
}