import { useEffect, useState } from 'react'
import { isDesktop } from '../api'
import { CLOSE_TO_TRAY_EVENT, readCloseToTray } from '../prefs'
import { t } from '../i18n'

type Win = import('@tauri-apps/api/window').Window

const withWindow = async <T,>(fn: (w: Win) => Promise<T>): Promise<T | undefined> => {
  const { getCurrentWindow } = await import('@tauri-apps/api/window')
  return fn(getCurrentWindow())
}

/**
 * 无边框窗口的自绘窗口按钮（Windows 风格：最小化 / 最大化·还原 / 关闭）。
 *
 * 三个按钮都是状态化的：最大化后中间那个要变成「还原」（双框图标 + 还原提示），
 * 而不是永远停在「最大化」。状态有三个来源，任何一个先到都算：
 *   1. 点击时按当前状态先翻转（乐观更新，避免 IPC 往返期间图标不动）；
 *   2. onResized 回读 is_maximized（双击标题栏、Win+↑、贴边吸附都会触发 resize）；
 *   3. 挂载后延时重读 + 窗口重新获得焦点时重读（兜住挂载瞬间 IPC 未就绪的竞态）。
 *
 * 浏览器（mock）模式下不渲染。
 */
export default function WindowControls() {
  const [maximized, setMaximized] = useState(false)
  const [closeToTray, setCloseToTray] = useState(readCloseToTray)

  useEffect(() => {
    if (!isDesktop) return
    let alive = true
    const timers: ReturnType<typeof setTimeout>[] = []
    const unlisteners: (() => void)[] = []

    void (async () => {
      let w: Win
      try {
        w = (await import('@tauri-apps/api/window')).getCurrentWindow()
      } catch {
        return
      }
      const sync = async () => {
        try {
          const m = await w.isMaximized()
          if (alive) setMaximized(m)
        } catch {
          /* 权限缺失或窗口已销毁时保持原状态，等下一次 resize / focus 再试 */
        }
      }

      // 挂载瞬间 WebView 与 Rust 侧可能还没完全就绪，量到 false 就会一直错下去，所以多量几次
      for (const delay of [0, 150, 600]) timers.push(setTimeout(() => void sync(), delay))

      try {
        unlisteners.push(await w.onResized(() => void sync()))
      } catch {
        /* 没有 resize 事件时还有点击与焦点两条路 */
      }
      try {
        unlisteners.push(await w.onFocusChanged(({ payload }) => { if (payload) void sync() }))
      } catch {
        /* 同上 */
      }
    })()

    return () => {
      alive = false
      timers.forEach(clearTimeout)
      unlisteners.forEach((fn) => fn())
    }
  }, [])

  useEffect(() => {
    const onChange = () => setCloseToTray(readCloseToTray())
    window.addEventListener(CLOSE_TO_TRAY_EVENT, onChange)
    return () => window.removeEventListener(CLOSE_TO_TRAY_EVENT, onChange)
  }, [])

  if (!isDesktop) return null

  const minimize = () => void withWindow((w) => w.minimize())

  const toggleMaximize = async () => {
    const before = maximized
    setMaximized(!before) // 先翻，别等 IPC
    try {
      await withWindow((w) => w.toggleMaximize())
    } catch {
      setMaximized(before)
      return
    }
    // 与系统对账一次；对不上就以系统为准（拖动吸附、Win+↑ 的最终状态由系统决定）
    setTimeout(() => {
      void withWindow((w) => w.isMaximized())
        .then((m) => { if (typeof m === 'boolean') setMaximized(m) })
        .catch(() => {})
    }, 260)
  }

  const close = () => void withWindow((w) => w.close())

  // 按钮在拖拽区内，吞掉 mousedown / 双击，避免点按钮变成拖窗口或切换最大化
  const stop = (e: React.MouseEvent) => {
    e.stopPropagation()
  }

  return (
    <div className="win-controls">
      <button type="button" title={t("最小化")} aria-label={t("最小化")} onMouseDown={stop} onDoubleClick={stop} onClick={minimize}>
        <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
          <path d="M2.4 6.4h7.2" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
        </svg>
      </button>

      <button
        type="button"
        title={maximized ? t("还原") : t("最大化")}
        aria-label={maximized ? t("还原") : t("最大化")}
        onMouseDown={stop}
        onDoubleClick={stop}
        onClick={() => void toggleMaximize()}
      >
        {maximized ? (
          <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
            <path d="M2.4 8.6V2.4h6.2" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" />
            <rect x="4.3" y="4.3" width="5.4" height="5.4" rx="0.7" stroke="currentColor" strokeWidth="1.3" />
          </svg>
        ) : (
          <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
            <rect x="2.6" y="2.6" width="6.8" height="6.8" rx="0.7" stroke="currentColor" strokeWidth="1.3" />
          </svg>
        )}
      </button>

      <button
        type="button"
        className="close"
        title={closeToTray ? t("关闭到托盘") : t("关闭并退出")}
        aria-label={closeToTray ? t("关闭到托盘") : t("关闭并退出")}
        onMouseDown={stop}
        onDoubleClick={stop}
        onClick={close}
      >
        <svg width="12" height="12" viewBox="0 0 12 12" fill="none">
          <path d="M2.8 2.8l6.4 6.4M9.2 2.8L2.8 9.2" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  )}