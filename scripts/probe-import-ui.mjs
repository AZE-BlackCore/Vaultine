// 临时探针 21：走真实 UI 路径打开「导入 / 导出」弹窗并截图
import { spawn } from 'node:child_process'
import { resolve, dirname } from 'node:path'
import { writeFileSync, mkdirSync, copyFileSync } from 'node:fs'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const outDir = resolve(root, 'build-debug/winprobe5')
mkdirSync(outDir, { recursive: true })
const workVault = resolve(root, 'build-debug/tmpvault/import-ui.vault')
copyFileSync(resolve(root, 'build-debug/tmpvault/shot-autosync.vault'), workVault)
const CDP_PORT = 9381

const app = spawn(resolve(root, 'build-debug/target/debug/vaultine.exe'), [], {
  env: {
    ...process.env,
    VAULTINE_VAULT_PATH: workVault,
    VAULTINE_NO_SINGLE_INSTANCE: '1',
    WEBVIEW2_USER_DATA_FOLDER: resolve(root, 'build-debug/tmpvault/webview2-probe21'),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${CDP_PORT}`,
  },
  stdio: ['ignore', 'pipe', 'pipe'],
})
app.stdout.on('data', () => {})
app.stderr.on('data', () => {})
const wait = (ms) => new Promise((r) => setTimeout(r, ms))

let ws = null, msgId = 0
const pending = new Map()
const connect = async () => {
  for (let i = 0; i < 60; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json()
      const page = list.find((t) => t.type === 'page')
      if (page) {
        const sock = new WebSocket(page.webSocketDebuggerUrl)
        await new Promise((res, rej) => { sock.onopen = res; sock.onerror = rej })
        sock.onmessage = (ev) => {
          const m = JSON.parse(ev.data)
          if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id) }
        }
        return sock
      }
    } catch {}
    await wait(500)
  }
  return null
}
ws = await connect()
if (!ws) { console.log('CDP 超时'); app.kill(); process.exit(1) }
const send = (method, params = {}) => new Promise((res) => { const id = ++msgId; pending.set(id, res); ws.send(JSON.stringify({ id, method, params })) })
const js = async (e) => {
  const r = await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true })
  return r.result?.result?.value
}
const clickAt = async (p) => {
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, button: 'left', clickCount: 1 })
    await wait(50)
  }
}
const centerOf = (sel) => js(`(() => { const b = document.querySelector(${JSON.stringify(sel)}); if (!b) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width/2, y: r.y + r.height/2 } })()`)
const shot = async (name) => {
  const r = await send('Page.captureScreenshot', { format: 'png' })
  if (r.result?.data) {
    writeFileSync(resolve(outDir, name), Buffer.from(r.result.data, 'base64'))
    console.log('截图', name)
  }
}

await wait(3500)

// 走 UI：聚焦主密码框 → 输入 → 点解锁
const inputSel = 'input[type=password]'
const p = await centerOf(inputSel)
if (!p) { console.log('找不到主密码框'); app.kill(); process.exit(1) }
await clickAt(p)
await wait(200)
await send('Input.insertText', { text: 'TestMaster#2026' })
await wait(200)
const unlockBtn = await js(`(() => { const b = [...document.querySelectorAll('button')].find(x => (x.textContent || '').trim() === '解锁'); if (!b) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width/2, y: r.y + r.height/2 } })()`)
if (!unlockBtn) { console.log('找不到解锁按钮'); app.kill(); process.exit(1) }
await clickAt(unlockBtn)
await wait(2500)
console.log('解锁后界面：', await js(`document.querySelector('.topbar') ? '已进入主界面' : '仍在锁屏'`))

const portBtn = await js(`(() => { const b = [...document.querySelectorAll('.icon-btn')].find(x => (x.getAttribute('title') || '').includes('导入')); if (!b) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width/2, y: r.y + r.height/2 } })()`)
if (portBtn) {
  await clickAt(portBtn)
  await wait(900)
  await shot('21-导入弹窗.png')
  // 展开「从 Bitwarden 导出怎么做」
  const det = await centerOf('.set-details summary')
  if (det) { await clickAt(det); await wait(400); await shot('22-导入说明展开.png') }
} else {
  console.log('找不到导入按钮')
}

try { ws.close() } catch {}
app.kill()
await wait(300)