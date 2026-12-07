import { useEffect, useState } from 'react'
import { isDesktop } from '../api'
import { CLOSE_TO_TRAY_EVENT, readCloseToTray } from '../prefs'

type Win = import('@tauri-apps/api/window').Window

const withWindow = async <T,>(fn: (w: Win) => Promise<T>): Promise<T | undefined> => {
  const { getCurrentWindow } = await import('@tauri-apps/api/window')
  return fn(getCurrentWindow())
}

/**
 * 无边框窗口的自绘窗口按钮（Windows 风格：最小化 / 最大化·还原 / 关闭）。
 *
 * 三个按钮都是状态化的：最大化后中间那个要变成「还原」（双框图标 + 还原提示），
 * 而不是永远停在「最大化」。系统侧触发的最大化（Win+↑、双击标题栏、贴边吸附）
 * 不会经过 onClick，所以状态靠 onResized 回读 is_maximized 同步。
 *
 * 浏览器（mock）模式下不渲染。
 */
export default function WindowControls() {
  const [maximized, setMaximized] = useState(false)
  const [closeToTray, setCloseToTray] = useState(readCloseToTray)

  useEffect(() => {
    if (!isDesktop) return
    let alive = true
    let unlisten: (() => void) | undefined
    void (async () => {
      try {
        const w = await (async () => (await import('@tauri-apps/api/window')).getCurrentWindow())()
        const sync = async () => {
          try {
            const m = await w.isMaximized()
            if (alive) setMaximized(m)
          } catch {
            /* 权限或窗口已销毁时保持原状态 */
          }
        }
        await sync()
        unlisten = await w.onResized(() => void sync())
      } catch {
        /* 非 Tauri 环境（或权限缺失）时保持未最大化外观 */
      }
    })()
    return () => {
      alive = false
      unlisten?.()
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
    await withWindow((w) => w.toggleMaximize())
    const m = await withWindow((w) => w.isMaximized())
    if (typeof m === 'boolean') setMaximized(m)
  }

  const close = () => void withWindow((w) => w.close())

  // 按钮在拖拽区内，吞掉 mousedown / 双击，避免点按钮变成拖窗口或切换最大化
  const stop = (e: React.MouseEvent) => {
    e.stopPropagation()
  }

  return (
    <div className="win-controls">
      <button type="button" title="最小化" aria-label="最小化" onMouseDown={stop} onDoubleClick={stop} onClick={minimize}>
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
          <path d="M2 5.5h6" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
        </svg>
      </button>

      <button
        type="button"
        title={maximized ? '还原' : '最大化'}
        aria-label={maximized ? '还原' : '最大化'}
        onMouseDown={stop}
        onDoubleClick={stop}
        onClick={() => void toggleMaximize()}
      >
        {maximized ? (
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
            <path d="M2 7.2V2h5.2" stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" strokeLinejoin="round" />
            <rect x="3.6" y="3.6" width="4.9" height="4.9" rx="0.6" stroke="currentColor" strokeWidth="1.1" />
          </svg>
        ) : (
          <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
            <rect x="2.2" y="2.2" width="5.6" height="5.6" rx="0.6" stroke="currentColor" strokeWidth="1.1" />
          </svg>
        )}
      </button>

      <button
        type="button"
        className="close"
        title={closeToTray ? '关闭到托盘' : '关闭并退出'}
        aria-label={closeToTray ? '关闭到托盘' : '关闭并退出'}
        onMouseDown={stop}
        onDoubleClick={stop}
        onClick={close}
      >
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
          <path d="M2.4 2.4l5.2 5.2M7.6 2.4L2.4 7.6" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  )
}