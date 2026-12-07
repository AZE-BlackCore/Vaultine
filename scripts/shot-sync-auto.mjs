// 截两张图：同步页的「自动同步」一栏、安全设置里的「历史版本预览」展开态。
//
// 用法：node scripts/shot-sync-auto.mjs [outDir]
// 前提：debug 版 vaultine.exe 已构建在 build-debug\target\debug\，且 build-debug\tmpvault 可写。
// 它自起一份假 WebDAV（scripts/fake-webdav.mjs），用一个临时库，不碰真库。
import { spawn } from 'node:child_process'
import { writeFileSync, mkdirSync, rmSync, existsSync } from 'node:fs'
import { resolve, dirname } from 'node:path'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const outDir = resolve(process.argv[2] || resolve(root, 'docs/screenshots'))
const exe = resolve(root, 'build-debug/target/debug/vaultine.exe')
const tmpDir = resolve(root, 'build-debug/tmpvault')
const vaultPath = resolve(tmpDir, 'shot-autosync.vault')
const histDir = resolve(tmpDir, 'history')
const DAV = 'http://127.0.0.1:8766/dav'
const DAV_USER = 'tester'
const DAV_PASS = 'secret-pass'
const MASTER = 'TestMaster#2026'
const CDP_PORT = 9338

if (!existsSync(exe)) {
  console.error('找不到 debug 版 exe：', exe)
  process.exit(1)
}
mkdirSync(tmpDir, { recursive: true })
mkdirSync(outDir, { recursive: true })
for (const f of [vaultPath, vaultPath + '.bak']) rmSync(f, { force: true })
rmSync(histDir, { recursive: true, force: true })

const t0 = Date.now()
const log = (...a) => console.log(`[${Date.now() - t0}ms]`, ...a)
setTimeout(() => { log('TIMEOUT'); process.exit(2) }, 180000)

const dav = spawn(process.execPath, [resolve(root, 'scripts/fake-webdav.mjs'), '8766', DAV_USER, DAV_PASS], {
  stdio: ['ignore', 'pipe', 'pipe'],
})
dav.stdout.on('data', () => {})
dav.stderr.on('data', () => {})
await new Promise((r) => setTimeout(r, 500))

const app = spawn(exe, [], {
  env: {
    ...process.env,
    VAULTINE_VAULT_PATH: vaultPath,
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${CDP_PORT}`,
  },
  stdio: ['ignore', 'pipe', 'pipe'],
})
app.stdout.on('data', () => {})
app.stderr.on('data', () => {})

let ws
let msgId = 0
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
  } catch { /* 还没起来 */ }
  await new Promise((r) => setTimeout(r, 500))
}
if (!ws) { log('CDP 连接超时'); process.exit(3) }

const wait = (ms) => new Promise((r) => setTimeout(r, ms))
const send = (method, params = {}) =>
  new Promise((res) => {
    const id = ++msgId
    pending.set(id, res)
    ws.send(JSON.stringify({ id, method, params }))
  })
const js = async (expr) => {
  const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true })
  if (r.error) return 'CDP_ERR: ' + JSON.stringify(r.error).slice(0, 160)
  if (r.result?.exceptionDetails) return 'EXC: ' + String(r.result.exceptionDetails.exception?.description || '').slice(0, 200)
  return r.result?.result?.value
}
const inv = async (cmd, args = {}) => {
  // WebView2 先给 about:blank 再换到 custom protocol，导航早期 evaluate 会撞
  // "Execution context was destroyed"；重试几次比死等更稳。
  let r
  for (let attempt = 0; attempt < 30; attempt++) {
    r = await js(`(async () => {
    for (let i = 0; i < 80; i++) {
      if (window.__TAURI_INTERNALS__) {
        try { return { ok: true, v: await window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)}) } }
        catch (e) { return { ok: false, e: String(e && e.message || e) } }
      }
      await new Promise(r => setTimeout(r, 100))
    }
    return { ok: false, e: 'tauri not ready' }
  })()`)
    if (typeof r !== 'string') break
    if (!/Execution context was destroyed|Cannot find context|CDP_ERR/.test(r)) break
    await wait(400)
  }
  if (typeof r === 'string') throw new Error(`${cmd}: ${r}`)
  if (!r.ok) throw new Error(`${cmd} 失败: ${r.e}`)
  return r.v
}

/* ---------------------------------------------------- 造数据（全走 IPC） */

const entry = (title, username, url) => ({
  entry: { id: '', title, username, password: 'S3cret!pass#7', url, tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
})

try {
  await inv('create_vault', { password: MASTER })
  await inv('unlock_vault', { password: MASTER })
  await inv('save_entry', entry('GitHub', 'octocat', 'https://github.com'))
  await inv('save_entry', entry('GitLab', 'octo', 'https://gitlab.com'))
  await inv('save_entry', entry('Cloudflare', 'ops@example.com', 'https://dash.cloudflare.com'))
  await inv('sync_save_config', {
    config: { enabled: true, base_url: DAV, username: DAV_USER, remote_path: 'personal.vault', allow_insecure: true, password: DAV_PASS },
  })
  await inv('sync_now', {})
  await inv('sync_set_auto', { minutes: 30 })
  log('数据就绪：临时库有 3 条，已配假 WebDAV 并同步，自动同步=30 分钟')

  // 让界面重新读一遍状态（上面都是 IPC，React 不知道发生了什么）
  await send('Page.reload')
  await wait(3500)

  log('unlock:', await js(`(() => {
    const input = document.querySelector('.pw-wrap input')
    if (!input) return 'no-input: ' + document.body.innerText.slice(0, 80)
    Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set.call(input, ${JSON.stringify(MASTER)})
    input.dispatchEvent(new Event('input', { bubbles: true }))
    document.querySelector('.lock-btn').click()
    return 'ok'
  })()`))
  await wait(2200)

  // 关掉动效，避免截到过渡中的半透明
  await js(`(() => { const s = document.createElement('style'); s.textContent = '*,*::before,*::after{animation:none!important;transition:none!important}'; document.head.appendChild(s); return 'ok' })()`)

  log('nav-sync:', await js(`(() => {
    const item = [...document.querySelectorAll('.nav-item')].find((el) => el.textContent.includes('同步'))
    if (!item) return 'no-nav'
    item.click()
    return 'ok'
  })()`))
  await wait(1500)

  const shoot = async (name, expr, scale = 2) => {
    const rect = await js(expr)
    if (!Array.isArray(rect)) { log('rect 失败', name, JSON.stringify(rect)); return null }
    await wait(400)
    const shot = await send('Page.captureScreenshot', {
      format: 'png',
      clip: { x: rect[0], y: rect[1], width: rect[2], height: rect[3], scale },
    })
    if (!shot.result?.data) { log('NO_DATA', name); return null }
    const out = resolve(outDir, name)
    writeFileSync(out, Buffer.from(shot.result.data, 'base64'))
    log('saved', out)
    return out
  }

  // 同步页：整窗截（和 README 里其它桌面截图一致，带侧栏与页面说明）
  await shoot('sync-webdav.png', `(() => [0, 0, window.innerWidth, window.innerHeight])()`, 1)

  /* ------------------------------------------- 历史版本预览（安全设置里） */

  log('settings:', await js(`(() => {
    const b = document.querySelector('.icon-btn[title^="安全设置"]')
    if (!b) return 'no-btn'
    b.click()
    return 'ok'
  })()`))
  await wait(1500)

  const blockOf = `[...document.querySelectorAll('.set-block')].find((el) => el.textContent.includes('历史版本'))`
  log('preview-click:', await js(`(() => {
    const b = ${blockOf}
    if (!b) return 'no-block'
    const btn = [...b.querySelectorAll('.hist-btn')].find((el) => el.textContent.includes('预览'))
    if (!btn) return 'no-btn'
    btn.click()
    return 'ok'
  })()`))
  await wait(1500)

  // 滚到该区块：用 rect 差值，别用 offsetTop（modal-card 不是定位祖先，会滚到底）
  const rect = await js(`(() => {
    const b = ${blockOf}
    if (!b) return null
    const card = document.querySelector('.modal-card')
    const c0 = card.getBoundingClientRect()
    const r0 = b.getBoundingClientRect()
    card.scrollTop += (r0.top - c0.top) - 26
    const r = b.getBoundingClientRect()
    const c = card.getBoundingClientRect()
    const top = Math.max(c.y + 4, r.y - 4)
    const height = Math.min(r.bottom + 4 - top, c.bottom - 4 - top)
    return [c.x + 6, top, c.width - 12, height]
  })()`)
  if (Array.isArray(rect)) {
    await wait(400)
    const shot = await send('Page.captureScreenshot', {
      format: 'png',
      clip: { x: rect[0], y: rect[1], width: rect[2], height: rect[3], scale: 2 },
    })
    if (shot.result?.data) {
      const out = resolve(outDir, 'settings-history.png')
      writeFileSync(out, Buffer.from(shot.result.data, 'base64'))
      log('saved', out)
    }
  } else {
    log('历史版本区块定位失败', JSON.stringify(rect))
  }

  const shots = await js(`[...document.querySelectorAll('.hist-prev-row')].length`)
  log('预览行数：', shots)
} catch (e) {
  log('中断：', e?.message || e)
  process.exitCode = 1
} finally {
  try { ws.close() } catch {}
  app.kill()
  dav.kill()
  await wait(300)
  process.exit(process.exitCode || 0)
}