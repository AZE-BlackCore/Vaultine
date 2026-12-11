// v1 → v2 格式升级实测：用 0.4.0 的正式绿色版写一个 v1 库，
// 再用 0.5.0 打开 / 保存升级成 v2，最后用 0.4.0 打开 v2 确认会被明确拒绝。
//
// 用法：node scripts/format-upgrade-e2e.mjs
// 前提：build-debug\target\debug\vaultine.exe 已构建；
//       release\Vaultine-Desktop-0.4.0-win-x64-portable.zip 还在（0.4.0 归档资产）。

import { spawn } from 'node:child_process'
import { readFileSync, existsSync, rmSync, mkdirSync } from 'node:fs'
import { resolve, dirname } from 'node:path'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const work = resolve(root, 'build-debug/format-upgrade')
const vaultPath = resolve(work, 'upgrade.vault')
const oldExe = resolve(work, '0.4.0/Vaultine.exe')
const newExe = resolve(root, 'build-debug/target/debug/vaultine.exe')
const MASTER = 'Upgrade#2026'
const oldZip = resolve(root, 'release/Vaultine-Desktop-0.4.0-win-x64-portable.zip')

if (!existsSync(newExe)) {
  console.error('找不到 0.5.0 debug exe：', newExe)
  process.exit(1)
}
if (!existsSync(oldExe)) {
  console.error('找不到 0.4.0 绿色版，先解压到：', oldExe, '\n  源 zip：', oldZip)
  process.exit(1)
}
mkdirSync(work, { recursive: true })
for (const f of [vaultPath, vaultPath + '.bak']) rmSync(f, { force: true })
rmSync(resolve(work, 'history'), { recursive: true, force: true })

let fails = 0
function check(name, ok, detail = '') {
  if (ok) console.log(`  ok   ${name}`)
  else {
    fails += 1
    console.log(`  FAIL ${name} ${detail}`)
  }
}
const versionByte = () => readFileSync(vaultPath)[4]

// ---------------------------------------------------------------- 起应用 + CDP

function launch(exe, port) {
  const app = spawn(exe, [], {
    env: {
      ...process.env,
      VAULTINE_VAULT_PATH: vaultPath,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port}`,
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  app.stdout.on('data', () => {})
  app.stderr.on('data', () => {})
  return app
}

async function connect(port) {
  let ws
  for (let i = 0; i < 90; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
      const page = list.find((t) => t.type === 'page')
      if (page) {
        ws = new WebSocket(page.webSocketDebuggerUrl)
        await new Promise((res, rej) => {
          ws.onopen = res
          ws.onerror = rej
        })
        return ws
      }
    } catch {
      /* 还没起来 */
    }
    await new Promise((r) => setTimeout(r, 500))
  }
  throw new Error('CDP 连接超时')
}

function makeInvoke(ws) {
  let msgId = 0
  const pending = new Map()
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data)
    if (m.id && pending.has(m.id)) {
      pending.get(m.id)(m)
      pending.delete(m.id)
    }
  }
  const evalJs = (expr) =>
    new Promise((res) => {
      const id = ++msgId
      pending.set(id, res)
      ws.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression: expr, awaitPromise: true, returnByValue: true } }))
    })
  return async (cmd, args = {}) => {
    let r
    for (let attempt = 0; attempt < 30; attempt++) {
      r = await evalJs(
        `(async () => {
          for (let i = 0; i < 60; i++) {
            if (window.__TAURI_INTERNALS__) {
              try { return { ok: true, v: await window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)}) } }
              catch (e) { return { ok: false, e: String(e && e.message || e) } }
            }
            await new Promise(r => setTimeout(r, 100));
          }
          return { ok: false, e: 'tauri not ready' }
        })()`,
      )
      const transient =
        r.error?.message?.includes('Execution context was destroyed') ||
        r.error?.message?.includes('Cannot find context')
      if (!transient) break
      await new Promise((r) => setTimeout(r, 300))
    }
    if (r.error) throw new Error('CDP 错误: ' + JSON.stringify(r.error))
    if (r.result?.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails))
    return r.result.result.value
  }
}

async function withApp(exe, port, fn) {
  const app = launch(exe, port)
  try {
    const ws = await connect(port)
    const r = await fn(makeInvoke(ws))
    ws.close()
    return r
  } finally {
    app.kill()
    await new Promise((r) => setTimeout(r, 800))
  }
}

// ---------------------------------------------------------------- 实测

try {
  console.log('\n[1] 0.4.0 写出 v1 库')
  await withApp(oldExe, 9337, async (inv) => {
    let r = await inv('create_vault', { password: MASTER })
    check('0.4.0 建库成功', r.ok, String(r.e))
    r = await inv('unlock_vault', { password: MASTER })
    check('0.4.0 解锁成功', r.ok, String(r.e))
    r = await inv('save_entry', {
      entry: { id: '', title: '升级前写入', username: 'old', password: 'Legacy!1', url: 'https://old.example', tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
    })
    check('0.4.0 写入条目成功', r.ok, String(r.e))
  })
  check('文件头版本字节 = 1', versionByte() === 1, String(versionByte()))

  console.log('\n[2] 0.5.0 打开 v1 → 保存 → 升级为 v2（条目保留）')
  await withApp(newExe, 9338, async (inv) => {
    let r = await inv('unlock_vault', { password: MASTER })
    check('0.5.0 能打开 v1 库', r.ok, String(r.e))
    r = await inv('list_entries')
    check('v1 条目读出来了', r.ok && r.v.some((e) => e.title === '升级前写入'), r.ok ? r.v.map((e) => e.title).join(',') : String(r.e))
    r = await inv('save_entry', {
      entry: { id: '', title: '升级后写入', username: 'new', password: 'Modern!2', url: 'https://new.example', tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
    })
    check('0.5.0 保存成功（触发写回）', r.ok, String(r.e))
  })
  check('文件头版本字节 = 2', versionByte() === 2, String(versionByte()))

  console.log('\n[3] 0.4.0 打开 v2 → 明确拒绝，文件不被改动')
  const v2Bytes = readFileSync(vaultPath)
  await withApp(oldExe, 9339, async (inv) => {
    const r = await inv('unlock_vault', { password: MASTER })
    check('0.4.0 拒绝 v2', !r.ok && /不支持的格式版本|格式版本/.test(r.e), String(r.e))
  })
  check('v2 文件未被 0.4.0 改写', readFileSync(vaultPath).length === v2Bytes.length)

  console.log(fails === 0 ? '\n全部通过' : `\n${fails} 项失败`)
  process.exit(fails === 0 ? 0 : 1)
} catch (e) {
  console.error('\n测试中断：', e?.message || e)
  process.exit(1)
}
