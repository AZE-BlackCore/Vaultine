import { api } from './api'
import { t } from './i18n'

export function relTime(unixSecs: number): string {
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSecs)
  if (diff < 60) return t("刚刚")
  if (diff < 3600) return t("{0} 分钟前", [Math.floor(diff / 60)])
  if (diff < 86_400) return t("{0} 小时前", [Math.floor(diff / 3600)])
  if (diff < 86_400 * 30) return t("{0} 天前", [Math.floor(diff / 86_400)])
  if (diff < 86_400 * 365) return t("{0} 个月前", [Math.floor(diff / 86_400 / 30)])
  return t("{0} 年前", [Math.floor(diff / 86_400 / 365)])
}

export function daysSince(unixSecs: number): number {
  return Math.floor((Date.now() / 1000 - unixSecs) / 86_400)
}

/** 由条目标题生成稳定的头像底色，避免依赖后端下发颜色 */
export function avatarStyle(title: string): { background: string; text: string } {
  const palettes = [
    'linear-gradient(140deg,#3a3f4b,#1c2129)',
    'linear-gradient(140deg,#ff9a3c,#f0576b)',
    'linear-gradient(140deg,#a259ff,#f24e1e)',
    'linear-gradient(140deg,#1677ff,#0a4fd0)',
    'linear-gradient(140deg,#e23b3b,#8f1b1b)',
    'linear-gradient(140deg,#35c48a,#137a54)',
    'linear-gradient(140deg,#6c8cff,#3a4bd8)',
    'linear-gradient(140deg,#f6821f,#e05a00)',
  ]
  let hash = 0
  for (const ch of title) hash = (hash * 31 + ch.charCodeAt(0)) >>> 0
  const text = title.trim().slice(0, 2).toUpperCase() || '··'
  return { background: palettes[hash % palettes.length], text }
}

export function strengthLabel(level: number): string {
  return [t("空"), t("弱"), t("一般"), t("良好"), t("强")][Math.max(0, Math.min(4, level))]
}

/**
 * 写剪贴板。`clearAfterMs > 0` 时到期自动清除（口令类文本必须传）。
 *
 * 桌面端优先交给 Rust：写入与到期清除都在主进程里做，清除前能读到真实内容做比对，
 * 因此不会出现「WebView 读不到剪贴板 → 到期无条件清空 → 抹掉用户刚复制的别的东西」。
 * 只有浏览器演示模式或 IPC 失败时，才退回下面这套 JS 实现。
 */
export async function copyToClipboard(text: string, clearAfterMs = 0): Promise<boolean> {
  if (clearAfterMs > 0 && (await api.copySecret(text, clearAfterMs))) return true
  const ok = await writeClipboard(text)
  if (ok && clearAfterMs > 0) scheduleClipboardClear(text, clearAfterMs)
  return ok
}

function scheduleClipboardClear(written: string, delayMs: number) {
  window.setTimeout(async () => {
    try {
      const current = await navigator.clipboard.readText()
      if (current !== written) return
    } catch {
      /* 读不到剪贴板：按无条件清空处理 */
    }
    try {
      await navigator.clipboard.writeText('')
    } catch {
      /* 清空失败就算了，不能阻塞主流程 */
    }
  }, delayMs)
}

async function writeClipboard(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text)
      return true
    }
  } catch {
    /* 降级处理 */
  }
  try {
    const ta = document.createElement('textarea')
    ta.value = text
    ta.style.position = 'fixed'
    ta.style.opacity = '0'
    document.body.appendChild(ta)
    ta.select()
    document.execCommand('copy')
    document.body.removeChild(ta)
    return true
  } catch {
    return false
  }
}