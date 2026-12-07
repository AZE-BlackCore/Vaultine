// 临时探针 20：在正式产物上端到端验证 Bitwarden 导入
// 用独立 vault 副本 + 独立 WebView2 数据目录，和用户正在跑的实例并存。
import { spawn } from 'node:child_process'
import { resolve, dirname } from 'node:path'
import { copyFileSync, writeFileSync, mkdirSync, existsSync } from 'node:fs'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const outDir = resolve(root, 'build-debug/winprobe5')
mkdirSync(outDir, { recursive: true })

const srcVault = resolve(root, 'build-debug/tmpvault/shot-autosync.vault')
const workVault = resolve(root, 'build-debug/tmpvault/import-e2e.vault')
copyFileSync(srcVault, workVault)
// 备份同目录里的旧文件不参与本次验证
const CDP_PORT = 9379
const tag = Date.now().toString(36)

const app = spawn(resolve(root, 'build-debug/target/debug/vaultine.exe'), [], {
  env: {
    ...process.env,
    VAULTINE_VAULT_PATH: workVault,
    VAULTINE_NO_SINGLE_INSTANCE: '1',
    WEBVIEW2_USER_DATA_FOLDER: resolve(root, `build-debug/tmpvault/webview2-probe20-${tag}`),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${CDP_PORT}`,
  },
  stdio: ['ignore', 'pipe', 'pipe'],
})
app.stdout.on('data', () => {})
app.stderr.on('data', () => {})
const wait = (ms) => new Promise((r) => setTimeout(r, ms))

let ws = null
let msgId = 0
const pending = new Map()
for (let i = 0; i < 80; i++) {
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
const invoke = (cmd, args = {}) =>
  js(`(async () => { try { return await window.__TAURI_INTERNALS__.invoke('${cmd}', ${JSON.stringify(args)}) } catch (e) { return 'ERR: ' + String(e) } })()`)

await wait(4000)

console.log('解锁：', JSON.stringify(await invoke('unlock_vault', { password: 'TestMaster#2026' })).slice(0, 120))
const before = await invoke('list_entries')
console.log('导入前条目数：', Array.isArray(before) ? before.length : before)

const report = await invoke('import_file', { path: resolve(root, 'scripts/fixtures/bitwarden-sample.json') })
console.log('导入结果：', JSON.stringify(report))

const after = await invoke('list_entries')
console.log('导入后条目数：', Array.isArray(after) ? after.length : after)
if (Array.isArray(after)) {
  for (const e of after.filter((x) => ['GitHub', '知乎', '路由器说明书', '招行 Visa', '常用收货信息'].includes(x.title))) {
    console.log(`  ${e.title} | ${e.username} | ${e.url} | tags=${(e.tags || []).join('/')} | totp=${e.has_totp} | fav=${e.favorite}`)
  }
}

// 再导一次同一份文件：判重必须全部跳过，条目数不变
const again = await invoke('import_file', { path: resolve(root, 'scripts/fixtures/bitwarden-sample.json') })
console.log('重复导入：', JSON.stringify(again))

// 拿单条详情核对密码 / TOTP / 备注
const gh = Array.isArray(after) ? after.find((x) => x.title === 'GitHub' && x.username === 'dev@example.com') : null
if (gh) {
  const full = await invoke('get_entry', { id: gh.id })
  if (full && typeof full === 'object') {
    console.log('GitHub 详情：', JSON.stringify({
      password: full.password,
      totp: full.totp_secret,
      urls: full.urls,
      note: full.note,
      updated_at: full.updated_at,
    }))
  }
}

// 打开「导入 / 导出」弹窗截图，确认说明文字与按钮
const btnRect = await js(`(() => {
  const b = [...document.querySelectorAll('.icon-btn')].find(x => (x.getAttribute('title') || '').includes('导入'));
  if (!b) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width/2, y: r.y + r.height/2 };
})()`)
if (btnRect) {
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) {
    await send('Input.dispatchMouseEvent', { type, x: btnRect.x, y: btnRect.y, button: 'left', clickCount: 1 })
    await wait(60)
  }
  await wait(900)
  const shot = await send('Page.captureScreenshot', { format: 'png' })
  if (shot.result?.data) {
    writeFileSync(resolve(outDir, '20-导入弹窗.png'), Buffer.from(shot.result.data, 'base64'))
    console.log('截图 20-导入弹窗.png')
  }
}

try { ws.close() } catch {}
app.kill()
await wait(300)


