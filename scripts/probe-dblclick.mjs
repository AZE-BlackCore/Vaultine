// 临时探针 9：双击标题栏空白处（Tauri 内置 toggle-maximize）后，按钮状态是否跟着变
import { spawn } from 'node:child_process'
import { resolve, dirname } from 'node:path'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const CDP_PORT = 9355
const app = spawn(resolve(root, 'build-debug/target/debug/vaultine.exe'), [], {
  env: {
    ...process.env,
    VAULTINE_VAULT_PATH: resolve(root, 'build-debug/tmpvault/shot-autosync.vault'),
    VAULTINE_NO_SINGLE_INSTANCE: '1',
    WEBVIEW2_USER_DATA_FOLDER: resolve(root, 'build-debug/tmpvault/webview2-probe9'),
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
const label = () => js(`document.querySelectorAll('.win-controls button')[1].getAttribute('aria-label')`)

await wait(3200)
console.log('初始:', await win('is_maximized'), await label())
const mouse = (type, x, y, clickCount) => send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount })
// 标题栏空白处双击
await mouse('mouseMoved', 700, 20, 0)
await mouse('mousePressed', 700, 20, 1)
await mouse('mouseReleased', 700, 20, 1)
await mouse('mousePressed', 700, 20, 2)
await mouse('mouseReleased', 700, 20, 2)
await wait(1500)
console.log('双击后:', await win('is_maximized'), await label())
// 再双击还原
await mouse('mousePressed', 700, 20, 1)
await mouse('mouseReleased', 700, 20, 1)
await mouse('mousePressed', 700, 20, 2)
await mouse('mouseReleased', 700, 20, 2)
await wait(1500)
console.log('再双击:', await win('is_maximized'), await label())

try { ws.close() } catch {}
app.kill()
await wait(300)