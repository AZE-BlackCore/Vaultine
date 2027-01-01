/**
 * 界面双语（简体中文 / English）。
 *
 * 用法：
 * - 文案以中文原文作为字典键：`t('保存')`。中文模式下原样返回，英文模式查 `EN` 表。
 * - 带参数的文案用 `{0}` / `{1}` 占位，调用处传数组：`t('已导出 {0} 条', [n])`。
 * - 没收录英文的键在英文模式下退回中文原文，不会抛错。
 * - 语言偏好存在 localStorage（不敏感，同 prefs.ts 的约定）；未设置时跟随系统语言：
 *   系统语言以 `zh` 开头用中文，其余用英文。
 * - 切换语言时通知订阅者（`useLang()`）；App 根组件调用一次即可触发整棵树重渲染。
 */
import { useSyncExternalStore } from 'react'
import { EN } from './en'

export type Lang = 'zh' | 'en'

/** 与 prefs.ts 同前缀；只存 'zh' / 'en' 这一个枚举，不涉及任何保险库数据 */
const LANG_KEY = 'vaultine.lang'

const listeners = new Set<() => void>()

function detectLang(): Lang {
  try {
    const saved = localStorage.getItem(LANG_KEY)
    if (saved === 'zh' || saved === 'en') return saved
  } catch {
    /* 隐私模式下读不到 localStorage 就跟随系统 */
  }
  try {
    const nav = (typeof navigator !== 'undefined' && navigator.language ? navigator.language : '').toLowerCase()
    if (!nav || nav.startsWith('zh')) return 'zh'
    return 'en'
  } catch {
    return 'zh'
  }
}

let currentLang: Lang = detectLang()

export function getLang(): Lang {
  return currentLang
}

function applyDocumentLang(): void {
  if (typeof document === 'undefined') return
  document.documentElement.lang = currentLang === 'zh' ? 'zh-CN' : 'en'
  // 标题是写死在 index.html 里的，这里随语言同步；不依赖 React 渲染时机
  document.title = currentLang === 'zh' ? 'Vaultine · 本地优先密码管理器' : 'Vaultine · Local-first password manager'
}

applyDocumentLang()

export function setLang(lang: Lang): void {
  if (lang !== 'zh' && lang !== 'en') return
  const changed = lang !== currentLang
  currentLang = lang
  try {
    localStorage.setItem(LANG_KEY, lang)
  } catch {
    /* 存不下就在本次会话生效 */
  }
  applyDocumentLang()
  if (changed) listeners.forEach((cb) => cb())
}

function subscribeLang(cb: () => void): () => void {
  listeners.add(cb)
  return () => {
    listeners.delete(cb)
  }
}

/** 订阅当前界面语言；在 App 根组件调用一次，切换语言时触发整棵树重渲染。 */
export function useLang(): Lang {
  return useSyncExternalStore(subscribeLang, getLang, () => 'zh')
}

/** 与界面语言一致的日期/数字格式区域设置；toLocaleString 等用这个，别写死 zh-CN */
export function localeTag(): string {
  return currentLang === 'zh' ? 'zh-CN' : 'en-US'
}

export type Vars = ReadonlyArray<string | number> | Record<string, string | number>

/** 取当前语言下 `zh` 的文案；`vars` 用于替换 `{0}` 或 `{name}` 占位。 */
export function t(zh: string, vars?: Vars): string {
  let s = currentLang === 'en' ? (EN[zh] ?? zh) : zh
  if (vars) {
    if (Array.isArray(vars)) {
      s = s.replace(/\{(\d+)\}/g, (m, i: string) => {
        const idx = Number(i)
        return idx < vars.length ? String(vars[idx]) : m
      })
    } else {
      const rec = vars as Record<string, string | number>
      s = s.replace(/\{(\w+)\}/g, (m, k: string) => (k in rec ? String(rec[k]) : m))
    }
  }
  return s
}
