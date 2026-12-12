import React from 'react'
import ReactDOM from 'react-dom/client'
import App from './App'
import { applyTheme, readTheme } from './prefs'
import './styles.css'

/** 首帧前先按偏好挂主题；index.html 里的内联脚本已经挡过第一帧，这里负责兜底和统一。 */
applyTheme(readTheme())

const desktop = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

/** 懒加载 IPC，避免为了两个启动打点又把 tauri api 拽进主 chunk 的求值路径。 */
let ipc: Promise<(<T>(cmd: string, args?: Record<string, unknown>) => Promise<T>) | null> | null = null
function call(cmd: string, args?: Record<string, unknown>) {
  if (!desktop) return
  ipc ??= import('@tauri-apps/api/core')
    .then((m) => m.invoke as <T>(c: string, a?: Record<string, unknown>) => Promise<T>)
    .catch(() => null)
  void ipc.then((f) => f?.(cmd, args)).catch(() => {})
}

/**
 * 启动打点。
 *
 * 白屏/黑屏不是一个点的问题，而是「窗口已显示 → WebView2 就绪 → 页面加载 → React 首帧」
 * 这四段里任何一段变长。这里把前端两个时间点报给 Rust，配合 `VAULTINE_BOOT_TRACE=1`
 * 写进 %TEMP%\vaultine-boot.log，才能知道慢在哪一段（见 src-tauri/src/boot_trace.rs）。
 * 未开启追踪时 Rust 侧直接丢弃，代价只有两次 IPC。
 */
function bootMark(stage: string) {
  call('boot_mark', { stage: `${stage}（导航 t+${Math.round(performance.now())}ms）` })
}

bootMark('前端 JS 开始执行')

/**
 * 亮窗口要赶在启动画面（index.html 的 #boot）已经画上之后、React 渲染之前：
 * - 早了：窗口是空的，又会看到黑屏；
 * - 晚了：Tauri 建 WebView2 本来就要 2~3s，再等 React 就是「点了图标好几秒没反应」。
 * 双 rAF 保证第一帧（启动画面）已经提交到合成器。
 */
requestAnimationFrame(() => {
  requestAnimationFrame(() => {
    bootMark('启动画面已绘制')
    call('boot_reveal')
  })
})

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
)

/**
 * React 首帧画出来后：撤启动画面，并让 Rust 去建托盘与浏览器桥（那边有 2.5 / 4s 兜底）。
 * 撤画面必须等双 rAF —— 单层时 DOM 可能还没提交，撤早了会露一帧空底，等于把黑屏挪个位置。
 */
requestAnimationFrame(() => {
  requestAnimationFrame(() => {
    bootMark('React 首帧已绘制')
    call('boot_ready')
    const boot = document.getElementById('boot')
    if (!boot) return
    boot.classList.add('gone')
    window.setTimeout(() => boot.remove(), 220)
  })
})