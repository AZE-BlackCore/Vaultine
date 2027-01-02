import { useMemo, useState } from 'react'
import { api } from '../api'
import type { BreachReport, HealthEntry, HealthReport } from '../types'
import { t } from '../i18n'

interface Props {
  report: HealthReport | null
  onFix: (entryId: string) => void
}

const levelText = (): string[] => [t('空密码'), t('弱'), t('一般'), t('良好'), t('强')]

const flagText = (): Record<string, string> => ({
  common: t('常见口令'),
  weak: t('强度不足'),
  reused: t('重复使用'),
  similar: t('近似复用'),
  stale: t('长期未改'),
  http: t('明文 HTTP'),
})

const filters = (): { key: string; text: string }[] => [
  { key: 'all', text: t('全部') },
  { key: 'high', text: t('高危') },
  { key: 'reused', text: t('复用') },
  { key: 'similar', text: t('近似') },
  { key: 'stale', text: t('过期') },
  { key: 'http', text: t('明文 HTTP') },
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
        <div className="page-title">{t("密码健康")}</div>
        <div className="page-sub">{t("解密后才会统计，正在读取…")}</div>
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
    <div className="view show health-page">
      <div className="page-title">{t("密码健康")}</div>
      <div className="page-sub">
        {t("强度、复用、过期、明文 HTTP 全部在本机判定；仅「泄露比对」需要联网，且只发送摘要前 5 位")}</div>

      <div className="health-layout">
        {/* 左栏：评分与风险概览 */}
        <aside className="health-left">
          <div className="card health-summary">
            <div className="health-score-row">
              <div
                className="score-ring"
                style={{ background: `conic-gradient(${ringColor(report.score)} 0 ${report.score}%, var(--panel-3) ${report.score}% 100%)` }}
              >
                <div className="score-inner">
                  <b>{report.score}</b>
                  <span>{t("健康评分")}</span>
                </div>
              </div>
              <div className="score-desc health-score-copy">
                <h3>{badCount === 0 ? t("没有发现高危问题") : t("{0} 个条目存在高危问题", [badCount])}</h3>
                <p>
                  {t("共")}{report.total} {t("个条目：弱口令")}{report.weak} {t("个、复用")}{report.reused} {t("个、近似复用")}{report.similar} {t("个、 超过一年未更新")}{report.stale} {t("个。平均")}{report.avg_length} {t("位、约")}{report.avg_bits} {t("bit； 启用 TOTP 的占")}{pct(report.totp_enabled, report.total)}{t("。")}
                </p>
                {risks > 0 && (
                  <p className="health-risks">
                    {t("一共")}{risks} {t("处待处理，下面的列表可以逐条跳过去改。")}</p>
                )}
              </div>
            </div>

            <div className="health-metric-grid">
              <div className="health-metric">
                <span>{t("弱口令（含常见口令）")}</span>
                <b style={{ color: 'var(--red)' }}>
                  {report.weak} <small>{t("个")}</small>
                </b>
              </div>
              <div className="health-metric">
                <span>{t("重复 / 近似复用")}</span>
                <b style={{ color: 'var(--amber)' }}>
                  {report.reused} <small>{t("复用")}</small> {report.similar} <small>{t("近似")}</small>
                </b>
              </div>
              <div className="health-metric">
                <span>{t("超过一年未更新")}</span>
                <b style={{ color: '#93a8ff' }}>
                  {report.stale} <small>{t("个")}</small>
                </b>
              </div>
              <div className="health-metric">
                <span>{t("明文 HTTP 站点")}</span>
                <b style={{ color: 'var(--text-2)' }}>
                  {report.insecure_url} <small>{t("个")}</small>
                </b>
              </div>
            </div>
          </div>
        </aside>

        {/* 中栏：逐条检测 */}
        <section className="card health-main">
          <div className="sec-label health-main-head">
            {t("逐条检测")}<span>{rows.length} / {report.entries.length} {t("条")}</span>
          </div>

          <div className="chips">
            {filters().map((f) => (
              <button
                key={f.key}
                className={`chip ${filter === f.key ? 'on' : ''}`}
                onClick={() => setFilter(f.key)}
              >
                {f.text}
              </button>
            ))}
          </div>

          {rows.length === 0 && <div className="empty" style={{ padding: '24px 0' }}>{t("这个分类下没有条目")}</div>}

          {rows.map((row) => (
            <div className="hrow" key={row.id}>
              <div className="hname">
                <b>{row.title}</b>
                <span>
                  {levelText()[row.strength] ?? '—'} · {row.bits} bit · {row.age_days} {t("天前改过")}{row.has_totp ? t(" · 有 2FA") : ''}
                </span>
              </div>

              <div className="hbar" title={`${levelText()[row.strength]} (${row.bits} bit)`}>
                {[1, 2, 3, 4].map((i) => (
                  <i
                    key={i}
                    className={i <= row.strength ? `on s${row.strength}` : ''}
                  />
                ))}
              </div>

              <div className="htags">
                {row.flags.length === 0 && <span className="htag ok">{t("无风险")}</span>}
                {row.flags.map((f) => (
                  <span key={f} className={`htag ${f === 'common' || f === 'weak' || f === 'reused' ? 'bad' : 'warn'}`}>
                    {flagText()[f] ?? f}
                  </span>
                ))}
              </div>

              <button className="issue-btn" onClick={() => onFix(row.id)}>
                {row.flags.length === 0 ? t("查看") : t("去修改")}
              </button>
            </div>
          ))}
        </section>

        {/* 右栏：联网泄露比对与本机检测口径 */}
        <aside className="health-right">
          <div className="card health-breach">
            <div className="sec-label health-side-title">
              {t("泄露比对")}<span>Have I Been Pwned</span>
            </div>
            <p className="set-hint">
              {t("本地算 SHA-1，只把")}<b>{t("前 5 位")}</b>{t("发给泄露库，取回同前缀的几百条摘要自行比对。 完整密码与完整摘要都不出本机，服务端也无法从 5 个字符反推任何密码。")}</p>

            <div className="set-actions" style={{ marginTop: 12 }}>
              <button className="lock-btn health-breach-btn" disabled={checking} onClick={() => void runBreach()}>
                {checking ? t("正在比对…") : breach ? t("重新检查") : t("检查是否出现在泄露库")}
              </button>
            </div>

            {breachErr && <div className="set-error" style={{ paddingLeft: 0 }}>{t("检查失败：")}{breachErr}</div>}

            {breach && (
              <div style={{ marginTop: 12 }}>
                <div className="row-line">
                  <span>{t("已比对")}</span>
                  <b>{breach.checked} {t("条")}{breach.skipped > 0 ? t("（{0} 条无密码已跳过）", [breach.skipped]) : ''}</b>
                </div>
                {breach.hits.length === 0 ? (
                  <div className="breach-ok">{t("未在已公开的泄露数据集中发现这些密码")}</div>
                ) : (
                  <>
                    <div className="breach-warn">{breach.hits.length} {t("条密码曾出现在泄露事件里，建议立刻更换")}</div>
                    {breach.hits.map((h) => (
                      <div className="hrow compact" key={h.entry_id}>
                        <div className="hname">
                          <b>{h.title}</b>
                          <span>{t("已出现约")}{h.count.toLocaleString()} {t("次")}</span>
                        </div>
                        <button className="issue-btn" onClick={() => onFix(h.entry_id)}>{t("去修改")}</button>
                      </div>
                    ))}
                  </>
                )}
              </div>
            )}
          </div>

          <div className="card health-rules">
            <div className="sec-label health-side-title">{t("检测口径")}</div>
            <div className="row-line">
              <span>{t("强度估算")}</span>
              <b>{t("长度 × 字符池，扣除键盘序列 / 重复 / 常见口令")}</b>
            </div>
            <div className="row-line">
              <span>{t("常见口令")}</span>
              <b>{t("内置字典 + 变形还原（P@ssw0rd 视同 password）")}</b>
            </div>
            <div className="row-line">
              <span>{t("复用")}</span>
              <b>{t("完全相同的密码，以及只差尾部的同根词干")}</b>
            </div>
            <div className="row-line">
              <span>{t("过期")}</span>
              <b>{t("超过 365 天没有改动过条目")}</b>
            </div>
            <div className="row-line">
              <span>{t("明文 HTTP")}</span>
              <b>{t("条目网址以 http:// 开头")}</b>
            </div>
            <p className="set-hint" style={{ marginTop: 12 }}>
              {t("这些都是启发式判断：评分低说明「值得看一眼」，不是「已经被攻破」。 真正的泄露与否，以泄露库比对结果为准。")}</p>
          </div>
        </aside>
      </div>
    </div>
  )
}
