// 临时探针 8：检查标题栏/按钮是否被 app-region: drag 覆盖（真机点击被吞的常见原因）
import { spawn } from 'node:child_process'
import { resolve, dirname } from 'node:path'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const CDP_PORT = 9353
const app = spawn(resolve(root, 'build-debug/target/debug/vaultine.exe'), [], {
  env: {
    ...process.env,
    VAULTINE_VAULT_PATH: resolve(root, 'build-debug/tmpvault/shot-autosync.vault'),
    VAULTINE_NO_SINGLE_INSTANCE: '1',
    WEBVIEW2_USER_DATA_FOLDER: resolve(root, 'build-debug/tmpvault/webview2-probe8'),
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
const js = async (e) => { const r = await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true }); if (r.result?.exceptionDetails) return 'ERR ' + JSON.stringify(r.result.exceptionDetails).slice(0, 200); return r.result?.result?.value }

await wait(3200)
console.log(await js(`(() => {
  const tb = document.querySelector('.titlebar')
  const btn = document.querySelectorAll('.win-controls button')
  const out = { titlebar: getComputedStyle(tb).getPropertyValue('-webkit-app-region') || '(empty)' }
  out.titlebarAppRegion = getComputedStyle(tb).getPropertyValue('app-region') || '(empty)'
  out.buttons = [...btn].map(b => ({
    t: b.getAttribute('aria-label'),
    appRegion: getComputedStyle(b).getPropertyValue('-webkit-app-region') || '(empty)',
    dragAttr: b.hasAttribute('data-tauri-drag-region'),
    pe: getComputedStyle(b).pointerEvents,
  }))
  const r = btn[1].getBoundingClientRect()
  const el = document.elementFromPoint(r.x + r.width/2, r.y + r.height/2)
  out.elementFromPointCenter = el ? (el.tagName + '.' + el.className + ' | ' + (el.closest('.win-controls') ? 'in-win-controls' : 'NOT-in-win-controls')) : null
  out.injectedStyle = [...document.querySelectorAll('style')].map(s => s.textContent || '').filter(t => t.includes('app-region')).join(' || ').slice(0, 400)
  out.dpr = devicePixelRatio
  return JSON.stringify(out, null, 1)
})()`))

try { ws.close() } catch {}
app.kill()
await wait(300)