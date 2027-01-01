import { useEffect, useState } from 'react'
import type { GenOptions, PhraseOptions } from '../types'
import { t } from '../i18n'

interface Props {
  open: boolean
  onClose: () => void
  generate: (opts: GenOptions) => Promise<string>
  generatePhrase: (opts: PhraseOptions) => Promise<string>
  onUse: (password: string) => void
}

type Mode = 'random' | 'phrase'

const separators = (): { value: string; label: string }[] => [
  { value: '-', label: t('连字符 -') },
  { value: '.', label: t('句点 .') },
  { value: '_', label: t('下划线 _') },
  { value: ' ', label: t('空格') },
]

export default function GenModal({ open, onClose, generate, generatePhrase, onUse }: Props) {
  const [mode, setMode] = useState<Mode>('random')
  const [length, setLength] = useState(18)
  const [upper, setUpper] = useState(true)
  const [lower, setLower] = useState(true)
  const [digits, setDigits] = useState(true)
  const [symbols, setSymbols] = useState(true)
  const [easy, setEasy] = useState(false)
  const [words, setWords] = useState(8)
  const [separator, setSeparator] = useState('-')
  const [output, setOutput] = useState('')

  const regen = () =>
    mode === 'random'
      ? generate({ length, upper, lower, digits, symbols })
      : generatePhrase({ words, separator })

  useEffect(() => {
    if (!open) return
    let alive = true
    regen().then((pwd) => {
      if (alive) setOutput(pwd)
    })
    return () => {
      alive = false
    }
    // regen 由下面这些输入决定，逐项列出比依赖函数本身更稳
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, mode, length, upper, lower, digits, symbols, words, separator])

  useEffect(() => {
    if (easy) {
      setSymbols(false)
    }
  }, [easy])

  if (!open) return null

  // 熵估算：随机密码按字符池，短语按 9.6 bit/词（词表 800 个）
  const bits =
    mode === 'random'
      ? Math.round(length * Math.log2(
          (upper ? 24 : 0) + (lower ? 25 : 0) + (digits ? 8 : 0) + (symbols ? 22 : 0) || 25,
        ))
      : Math.round(words * 9.6)

  return (
    <div className="modal show" onClick={(e) => { if (e.target === e.currentTarget) onClose() }}>
      <div className="modal-card">
        <div className="modal-head">
          <h3>{t("密码生成器")}</h3>
          <div className="close-x" onClick={onClose}>✕</div>
        </div>

        <div className="gen-tabs">
          <button className={`gen-tab ${mode === 'random' ? 'on' : ''}`} onClick={() => setMode('random')}>
            {t("随机密码")}</button>
          <button className={`gen-tab ${mode === 'phrase' ? 'on' : ''}`} onClick={() => setMode('phrase')}>
            {t("口令短语")}</button>
        </div>

        <div className="gen-out">
          <b>{output || t("生成中…")}</b>
          <button className="f-btn" title={t("重新生成")} onClick={() => regen().then(setOutput)}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
              <path d="M21 12a9 9 0 1 1-3-6.7" />
              <path d="M21 4v5h-5" />
            </svg>
          </button>
        </div>

        {mode === 'random' ? (
          <>
            <div className="gen-row">
              <span>{t("长度")}</span>
              <span style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <input type="range" min={8} max={48} value={length} onChange={(e) => setLength(Number(e.target.value))} />
                <b style={{ width: 20, textAlign: 'right', color: 'var(--text)', fontWeight: 500 }}>{length}</b>
              </span>
            </div>

            <div className="gen-row">
              <span>{t("大写字母 A-Z")}</span>
              <div className={`switch ${upper ? 'on' : ''}`} onClick={() => setUpper((v) => !v)} />
            </div>
            <div className="gen-row">
              <span>{t("小写字母 a-z")}</span>
              <div className={`switch ${lower ? 'on' : ''}`} onClick={() => setLower((v) => !v)} />
            </div>
            <div className="gen-row">
              <span>{t("数字 0-9")}</span>
              <div className={`switch ${digits ? 'on' : ''}`} onClick={() => setDigits((v) => !v)} />
            </div>
            <div className="gen-row">
              <span>{t("符号 !@#$%")}</span>
              <div className={`switch ${symbols ? 'on' : ''}`} onClick={() => setSymbols((v) => !v)} />
            </div>
            <div className="gen-row" style={{ borderTop: '1px solid var(--line-soft)', marginTop: 8, paddingTop: 12 }}>
              <span>{t("易混淆字符（0O1lI）")}</span>
              <div className={`switch ${easy ? 'on' : ''}`} onClick={() => setEasy((v) => !v)} />
            </div>
          </>
        ) : (
          <>
            <div className="gen-row">
              <span>{t("单词数")}</span>
              <span style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <input type="range" min={4} max={12} value={words} onChange={(e) => setWords(Number(e.target.value))} />
                <b style={{ width: 20, textAlign: 'right', color: 'var(--text)', fontWeight: 500 }}>{words}</b>
              </span>
            </div>
            <div className="gen-row">
              <span>{t("分隔符")}</span>
              <span style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                {separators().map((s) => (
                  <button
                    key={s.value}
                    className={`gen-sep ${separator === s.value ? 'on' : ''}`}
                    onClick={() => setSeparator(s.value)}
                  >
                    {s.label}
                  </button>
                ))}
              </span>
            </div>
            <p className="set-hint" style={{ marginTop: 10 }}>
              {t("短语比同样长度的随机密码更好念、更好记，熵约")}{bits} {t("bit。 词表是 800 个常见英文短词，只有小写字母，不出现空格以外的符号。")}</p>
          </>
        )}

        <p className="set-hint" style={{ marginTop: 8 }}>
          {t("估算强度约")}<b>{bits}</b> bit{mode === 'phrase' ? t("（9.6 bit/词）") : ''}{t("。")}
        </p>

        <button
          className="lock-btn"
          style={{ marginTop: 14 }}
          onClick={() => {
            onUse(output)
            onClose()
          }}
        >
          {t("使用该")}{mode === 'phrase' ? t("短语") : t("密码")}
        </button>
      </div>
    </div>
  )
}
