// 临时探针 18：CDP 真实按下/松开，每次点击前重算坐标；确认图标与窗口状态一一对应
import { spawn, execFileSync } from 'node:child_process'
import { resolve, dirname } from 'node:path'
import { writeFileSync, mkdirSync } from 'node:fs'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const PS = 'C:\\Program Files\\PowerShell\\7\\pwsh.exe'
const outDir = resolve(root, 'build-debug/winprobe3')
mkdirSync(outDir, { recursive: true })
const CDP_PORT = 9377
const app = spawn(resolve(root, 'build-debug/target/debug/vaultine.exe'), [], {
  env: {
    ...process.env,
    VAULTINE_VAULT_PATH: resolve(root, 'build-debug/tmpvault/shot-autosync.vault'),
    VAULTINE_NO_SINGLE_INSTANCE: '1',
    WEBVIEW2_USER_DATA_FOLDER: resolve(root, 'build-debug/tmpvault/webview2-probe18'),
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
const win = async (cmd) => js(`(async () => { try { return await window.__TAURI_INTERNALS__.invoke('plugin:window|${cmd}', { label: 'main' }) } catch (e) { return String(e) } })()`)
const lab = () => js(`[...document.querySelectorAll('.win-controls button')].map(b => b.getAttribute('aria-label')).join('/')`)
const geo = (i) => js(`(() => { const b = document.querySelectorAll('.win-controls button')[${i}]; const r = b.getBoundingClientRect(); return { x: r.x + r.width/2, y: r.y + r.height/2 } })()`)
const mouse = (type, p, clickCount = 1) => send('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', clickCount })
const click = async (i) => {
  const p = await geo(i)
  await mouse('mouseMoved', p, 0); await wait(70)
  await mouse('mousePressed', p); await wait(40)
  await mouse('mouseReleased', p)
  await wait(1200)
}
const shot = async (name) => {
  const clip = await js(`(() => { const r = document.querySelector('.win-controls').getBoundingClientRect(); return { x: r.x - 16, y: 0, width: r.width + 16, height: r.height, scale: 2 } })()`)
  const r = await send('Page.captureScreenshot', { format: 'png', clip })
  if (r.result?.data) { writeFileSync(resolve(outDir, name), Buffer.from(r.result.data, 'base64')); console.log('截图', name) }
}
const st = async (tag) => console.log(tag.padEnd(14), `max=${await win('is_maximized')} min=${await win('is_minimized')} buttons=${await lab()}`)

await wait(3500)
await st('初始')
await click(1); await st('点最大化'); await shot('11-最大化.png')
await click(1); await st('点还原'); await shot('12-还原.png')
await click(0); await st('点最小化')
await win('show'); await win('unminimize'); await wait(900); await st('托盘恢复')

// 再用系统级真实点击确认一次（点击前重算坐标）
const osClick = (p) => {
  const out = execFileSync(PS, ['-NoProfile', '-File', resolve(root, 'scripts/os-click.ps1'), '-ProcessId', String(app.pid), '-CssX', String(p.x), '-CssY', String(p.y), '-Dpr', '2'], { encoding: 'utf8' }).trim()
  return JSON.parse(out.split(/\r?\n/).pop())
}
const p1 = await geo(1)
console.log('系统点击', JSON.stringify(osClick(p1)))
await wait(1300); await st('系统点击后')
await shot('13-系统点击后.png')

try { ws.close() } catch {}
app.kill()
await wait(300)