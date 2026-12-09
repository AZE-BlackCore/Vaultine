// 临时探针 22：确认界面上的版本号跟包一致（锁屏页脚 v0.3.0）
import { spawn } from 'node:child_process'
import { resolve, dirname } from 'node:path'
import { writeFileSync, mkdirSync } from 'node:fs'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const outDir = resolve(root, 'build-debug/winprobe6')
mkdirSync(outDir, { recursive: true })
const CDP_PORT = 9383

const app = spawn(resolve(root, 'build/target/release/vaultine.exe'), [], {
  env: {
    ...process.env,
    VAULTINE_VAULT_PATH: resolve(root, 'build-debug/tmpvault/shot-autosync.vault'),
    VAULTINE_NO_SINGLE_INSTANCE: '1',
    WEBVIEW2_USER_DATA_FOLDER: resolve(root, 'build-debug/tmpvault/webview2-probe22'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${CDP_PORT}`,
  },
  stdio: ['ignore', 'pipe', 'pipe'],
})
app.stdout.on('data', () => {})
app.stderr.on('data', () => {})
const wait = (ms) => new Promise((r) => setTimeout(r, ms))

let ws = null, msgId = 0
const pending = new Map()
for (let i = 0; i < 60; i++) {
  try {
    const list = await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json()
    const page = list.find((t) => t.type === 'page')
    if (page) {
      ws = new WebSocket(page.webSocketDebuggerUrl)
      await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej })
      ws.onmessage = (ev) => {
        const m = JSON.parse(ev.data)
        if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id) }
      }
      break
    }
  } catch {}
  await wait(500)
}
if (!ws) { console.log('CDP 超时'); app.kill(); process.exit(1) }
const send = (method, params = {}) => new Promise((res) => { const id = ++msgId; pending.set(id, res); ws.send(JSON.stringify({ id, method, params })) })
const js = async (e) => {
  const r = await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true })
  return r.result?.result?.value
}

await wait(4000)
console.log('界面版本标记：', await js(`(() => { const t = document.body.innerText; const m = t.match(/v\\d+\\.\\d+\\.\\d+/g); return m ? m.join(',') : '未找到' })()`))
const meta = await js(`(async () => { try { return await window.__TAURI_INTERNALS__.invoke('plugin:app|version') } catch (e) { return String(e) } })()`)
console.log('Tauri app version：', meta)
const shot = await send('Page.captureScreenshot', { format: 'png' })
if (shot.result?.data) {
  writeFileSync(resolve(outDir, '30-锁屏版本号.png'), Buffer.from(shot.result.data, 'base64'))
  console.log('截图 30-锁屏版本号.png')
}
try { ws.close() } catch {}
app.kill()
await wait(300)