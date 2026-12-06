import { isDesktop } from '../api'

/**
 * 无边框窗口的自绘窗口按钮（Windows 风格：最小化 / 最大化 / 关闭）。
 * 浏览器（mock）模式下不渲染。
 */
export default function WindowControls() {
  if (!isDesktop) return null

  const withWindow = async (fn: (w: import('@tauri-apps/api/window').Window) => Promise<void>) => {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    await fn(getCurrentWindow())
  }

  return (
    <div className="win-controls">
      <button type="button" title="最小化" onClick={() => withWindow((w) => w.minimize())}>
        <svg width="10" height="10" viewBox="0 0 10 10">
          <path d="M2 5h6" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
        </svg>
      </button>
      <button type="button" title="最大化 / 还原" onClick={() => withWindow((w) => w.toggleMaximize())}>
        <svg width="10" height="10" viewBox="0 0 10 10" fill="none">
          <rect x="2.2" y="2.2" width="5.6" height="5.6" rx="1" stroke="currentColor" strokeWidth="1.1" />
        </svg>
      </button>
      <button type="button" className="close" title="关闭" onClick={() => withWindow((w) => w.close())}>
        <svg width="10" height="10" viewBox="0 0 10 10">
          <path d="M2.4 2.4l5.2 5.2M7.6 2.4L2.4 7.6" stroke="currentColor" strokeWidth="1.2" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  )
}