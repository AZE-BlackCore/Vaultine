import { useEffect, useState } from 'react'
import type { GenOptions } from '../types'

interface Props {
  open: boolean
  onClose: () => void
  generate: (opts: GenOptions) => Promise<string>
  onUse: (password: string) => void
}

export default function GenModal({ open, onClose, generate, onUse }: Props) {
  const [length, setLength] = useState(18)
  const [upper, setUpper] = useState(true)
  const [lower, setLower] = useState(true)
  const [digits, setDigits] = useState(true)
  const [symbols, setSymbols] = useState(true)
  const [easy, setEasy] = useState(false)
  const [output, setOutput] = useState('')

  useEffect(() => {
    if (!open) return
    let alive = true
    generate({ length, upper, lower, digits, symbols }).then((pwd) => {
      if (alive) setOutput(pwd)
    })
    return () => {
      alive = false
    }
  }, [open, length, upper, lower, digits, symbols, generate])

  useEffect(() => {
    if (easy) {
      setSymbols(false)
    }
  }, [easy])

  if (!open) return null

  return (
    <div className="modal show" onClick={(e) => { if (e.target === e.currentTarget) onClose() }}>
      <div className="modal-card">
        <div className="modal-head">
          <h3>密码生成器</h3>
          <div className="close-x" onClick={onClose}>✕</div>
        </div>
        <div className="gen-out">
          <b>{output || '生成中…'}</b>
          <button className="f-btn" title="重新生成" onClick={() => generate({ length, upper, lower, digits, symbols }).then(setOutput)}>
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
              <path d="M21 12a9 9 0 1 1-3-6.7" />
              <path d="M21 4v5h-5" />
            </svg>
          </button>
        </div>

        <div className="gen-row">
          <span>长度</span>
          <span style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <input type="range" min={8} max={48} value={length} onChange={(e) => setLength(Number(e.target.value))} />
            <b style={{ width: 20, textAlign: 'right', color: 'var(--text)', fontWeight: 500 }}>{length}</b>
          </span>
        </div>

        <div className="gen-row">
          <span>大写字母 A-Z</span>
          <div className={`switch ${upper ? 'on' : ''}`} onClick={() => setUpper((v) => !v)} />
        </div>
        <div className="gen-row">
          <span>小写字母 a-z</span>
          <div className={`switch ${lower ? 'on' : ''}`} onClick={() => setLower((v) => !v)} />
        </div>
        <div className="gen-row">
          <span>数字 0-9</span>
          <div className={`switch ${digits ? 'on' : ''}`} onClick={() => setDigits((v) => !v)} />
        </div>
        <div className="gen-row">
          <span>符号 !@#$%</span>
          <div className={`switch ${symbols ? 'on' : ''}`} onClick={() => setSymbols((v) => !v)} />
        </div>
        <div className="gen-row" style={{ borderTop: '1px solid var(--line-soft)', marginTop: 8, paddingTop: 12 }}>
          <span>易混淆字符（0O1lI）</span>
          <div className={`switch ${easy ? 'on' : ''}`} onClick={() => setEasy((v) => !v)} />
        </div>

        <button
          className="lock-btn"
          style={{ marginTop: 14 }}
          onClick={() => {
            onUse(output)
            onClose()
          }}
        >
          使用该密码
        </button>
      </div>
    </div>
  )
}