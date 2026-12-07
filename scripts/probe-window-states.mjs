// 临时探针 5：窗口按钮三态（默认 / 最大化 / 还原）+ 按下反馈截图
import { spawn } from 'node:child_process'
import { resolve, dirname } from 'node:path'
import { writeFileSync, mkdirSync } from 'node:fs'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const outDir = resolve(root, 'build-debug/winprobe2')
mkdirSync(outDir, { recursive: true })
const exe = resolve(root, 'build-debug/target/debug/vaultine.exe')
const vaultPath = resolve(root, 'build-debug/tmpvault/shot-autosync.vault')
const CDP_PORT = 9344
const app = spawn(exe, [], {
  env: {
    ...process.env,
    VAULTINE_VAULT_PATH: vaultPath,
    VAULTINE_NO_SINGLE_INSTANCE: '1',
    WEBVIEW2_USER_DATA_FOLDER: resolve(root, 'build-debug/tmpvault/webview2-probe5'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${CDP_PORT}`,
  },
  stdio: ['ignore', 'pipe', 'pipe'],
})
app.stdout.on('data', () => {})
app.stderr.on('data', () => {})
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
let ws, msgId = 0
const pending = new Map()
for (let i = 0; i < 60; i++) {
  try {
    const list = await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json()
    const page = list.find((t) => t.type === 'page')
    if (page) {
      ws = new WebSocket(page.webSocketDebuggerUrl)
      await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
      ws.onmessage = (ev) => { const m = JSON.parse(ev.data); if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id) } }
      break
    }
  } catch {}
  await wait(500)
}
if (!ws) { console.log('CDP 超时'); process.exit(1) }
const send = (method, params = {}) => new Promise((res) => { const id = ++msgId; pending.set(id, res); ws.send(JSON.stringify({ id, method, params })) })
const js = async (e) => { const r = await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }); return r.result?.result?.value }

const geo = () => js(`(() => [...document.querySelectorAll('.win-controls button')].map(b => { const r = b.getBoundingClientRect(); return { t: b.getAttribute('aria-label'), cx: r.x + r.width/2, cy: r.y + r.height/2 } }))()`)
const shot = async (name, clip) => {
  const r = await send('Page.captureScreenshot', { format: 'png', ...(clip ? { clip: { ...clip, scale: 2 } } : {}) })
  if (r.result?.data) { writeFileSync(resolve(outDir, name), Buffer.from(r.result.data, 'base64')); console.log('截图', name) }
  else console.log('截图失败', name, JSON.stringify(r).slice(0, 120))
}
const barClip = async () => {
  const b = await js(`(() => { const r = document.querySelector('.win-controls').getBoundingClientRect(); return { x: r.x - 60, y: 0, width: r.width + 60, height: r.height } })()`)
  return b
}
const labels = async () => (await geo()).map((g) => g.t)
const mouse = (type, x, y) => send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })

await wait(3200)
console.log('初始标签:', JSON.stringify(await labels()))
await shot('01-默认-标题栏按钮.png', await barClip())

let g = await geo()
await mouse('mouseMoved', g[1].cx, g[1].cy)
await wait(250)
await shot('02-悬停-最大化.png', await barClip())

// 按下不松开：看按下态
await mouse('mousePressed', g[2].cx, g[2].cy)
await wait(220)
await shot('03-按下-关闭.png', await barClip())
await mouse('mouseReleased', g[2].cx, g[2].cy)
await wait(1500)
console.log('点关闭后（应变隐藏条也不一定）：', await js('window.outerWidth'))

// 重新显示（关闭可能把窗口收托盘，用 CDP 继续不可靠，先看是否还活着）
const visible = await js(`(async () => { try { return await window.__TAURI_INTERNALS__.invoke('plugin:window|is_visible', { label: 'main' }) } catch (e) { return String(e) } })()`)
console.log('visible:', visible)
if (visible === false) {
  await js(`(async () => { try { await window.__TAURI_INTERNALS__.invoke('plugin:window|show', { label: 'main' }) } catch (e) {} })()`)
  await wait(600)
}

// 真实点击最大化
g = await geo()
await mouse('mouseMoved', g[1].cx, g[1].cy)
await wait(150)
await mouse('mousePressed', g[1].cx, g[1].cy)
await mouse('mouseReleased', g[1].cx, g[1].cy)
await wait(1500)
console.log('最大化后标签:', JSON.stringify(await labels()))
console.log('最大化后 max:', await js(`(async () => { try { return await window.__TAURI_INTERNALS__.invoke('plugin:window|is_maximized', { label: 'main' }) } catch (e) { return String(e) } })()`))
await shot('04-最大化-标题栏按钮.png', await barClip())

// 真实点击还原
g = await geo()
await mouse('mouseMoved', g[1].cx, g[1].cy)
await wait(150)
await mouse('mousePressed', g[1].cx, g[1].cy)
await mouse('mouseReleased', g[1].cx, g[1].cy)
await wait(1500)
console.log('还原后标签:', JSON.stringify(await labels()))
await shot('05-还原-标题栏按钮.png', await barClip())

// 真实点击最小化
g = await geo()
await mouse('mouseMoved', g[0].cx, g[0].cy)
await wait(150)
await mouse('mousePressed', g[0].cx, g[0].cy)
await mouse('mouseReleased', g[0].cx, g[0].cy)
await wait(1200)
console.log('最小化后 min:', await js(`(async () => { try { return await window.__TAURI_INTERNALS__.invoke('plugin:window|is_minimized', { label: 'main' }) } catch (e) { return String(e) } })()`))
console.log('前端 unminimize:', JSON.stringify(await js(`(async () => { try { await window.__TAURI_INTERNALS__.invoke('plugin:window|unminimize', { label: 'main' }); return 'ok' } catch (e) { return String(e.message || e) } })()`)))

try { ws.close() } catch {}
app.kill()
await wait(300)