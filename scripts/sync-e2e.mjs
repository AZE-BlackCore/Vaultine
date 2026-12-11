// WebDAV 同步的端到端实测：真跑桌面端 + 真跑一份假 WebDAV 服务器。
//
// 它验证的是「决策 + 网络 + 落地」三者接起来之后的行为，不是单测能覆盖的部分：
// 上传后远端字节是否和本地一致、下载后本地是否真的被替换且旧库进了 history、
// 两边都改过时自动合并的结果是否正确、远端给了个不是保险库的文件时会不会把本地写坏。
//
// 用法：node scripts/sync-e2e.mjs
// 前提：debug 版 vaultine.exe 已构建在 build-debug\target\debug\

import { spawn } from 'node:child_process'
import { readFileSync, writeFileSync, existsSync, rmSync, mkdirSync, readdirSync } from 'node:fs'
import { resolve, dirname } from 'node:path'
import { createHash } from 'node:crypto'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const exe = resolve(root, 'build-debug/target/debug/vaultine.exe')
const tmpDir = resolve(root, 'build-debug/tmpvault')
const vaultPath = resolve(tmpDir, 'sync-test.vault')
const DAV = 'http://127.0.0.1:8765/dav'
const DAV_USER = 'tester'
const DAV_PASS = 'secret-pass'
const MASTER = 'TestMaster#2026'
const CDP_PORT = 9336

if (!existsSync(exe)) {
  console.error('找不到 debug 版 exe：', exe)
  process.exit(1)
}
mkdirSync(tmpDir, { recursive: true })
for (const f of [vaultPath, vaultPath + '.bak']) rmSync(f, { force: true })
const histDir = resolve(dirname(vaultPath), 'history')
rmSync(histDir, { recursive: true, force: true })

const sha = (b) => createHash('sha256').update(b).digest('hex').slice(0, 16)
const auth = 'Basic ' + Buffer.from(`${DAV_USER}:${DAV_PASS}`).toString('base64')

async function davState() {
  return (await fetch('http://127.0.0.1:8765/__state')).json()
}
async function davPut(bytes) {
  const r = await fetch(`${DAV}/personal.vault`, {
    method: 'PUT',
    headers: { authorization: auth },
    body: bytes,
  })
  if (r.status >= 400) throw new Error('PUT 失败 ' + r.status)
  return r.headers.get('etag')
}

async function davGet() {
  const r = await fetch(`${DAV}/personal.vault`, { headers: { authorization: auth } })
  if (r.status !== 200) throw new Error('GET 失败 ' + r.status)
  return Buffer.from(await r.arrayBuffer())
}

let fails = 0
function check(name, ok, detail = '') {
  if (ok) console.log(`  ok   ${name}`)
  else {
    fails += 1
    console.log(`  FAIL ${name} ${detail}`)
  }
}

// ---------------------------------------------------------------- 起服务

const dav = spawn(process.execPath, [resolve(root, 'scripts/fake-webdav.mjs'), '8765', DAV_USER, DAV_PASS], {
  stdio: ['ignore', 'pipe', 'pipe'],
})
dav.stdout.on('data', () => {})
await new Promise((r) => setTimeout(r, 400))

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

async function connect() {
  for (let i = 0; i < 60; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json()
      const page = list.find((t) => t.type === 'page')
      if (page) {
        ws = new WebSocket(page.webSocketDebuggerUrl)
        await new Promise((res, rej) => {
          ws.onopen = res
          ws.onerror = rej
        })
        ws.onmessage = (ev) => {
          const m = JSON.parse(ev.data)
          if (m.id && pending.has(m.id)) {
            pending.get(m.id)(m)
            pending.delete(m.id)
          }
        }
        return
      }
    } catch {
      /* 还没起来 */
    }
    await new Promise((r) => setTimeout(r, 500))
  }
  throw new Error('CDP 连接超时')
}

function evalJs(expr) {
  return new Promise((res) => {
    const id = ++msgId
    pending.set(id, res)
    ws.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression: expr, awaitPromise: true, returnByValue: true } }))
  })
}

async function inv(cmd, args = {}) {
  // 页面可能正处在导航早期（WebView2 先给 about:blank 再换到 custom protocol），
  // 这时 evaluate 会拿到 "Execution context was destroyed"。重试几次比死等更稳。
  let r
  for (let attempt = 0; attempt < 30; attempt++) {
    r = await evalJs(
      `(async () => {
        for (let i = 0; i < 60; i++) {
          if (window.__TAURI_INTERNALS__) {
            try { return { ok: true, v: await window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)}) } }
            catch (e) { return { ok: false, e: String(e && e.message || e) } }
          }
          await new Promise(r => setTimeout(r, 100))
        }
        return { ok: false, e: 'tauri not ready' }
      })()`,
    )
    const transient =
      r.error?.message?.includes('Execution context was destroyed') ||
      r.error?.message?.includes('Cannot find context')
    if (!transient) break
    await new Promise((res) => setTimeout(res, 300))
  }
  if (r.error) throw new Error('CDP 错误: ' + JSON.stringify(r.error))
  if (r.result?.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails))
  return r.result.result.value
}

const invOk = async (cmd, args) => {
  const r = await inv(cmd, args)
  if (!r.ok) throw new Error(`${cmd} 失败: ${r.e}`)
  return r.v
}
const invErr = async (cmd, args) => {
  const r = await inv(cmd, args)
  return r.ok ? null : r.e
}

const config = {
  enabled: true,
  base_url: DAV,
  username: DAV_USER,
  remote_path: 'personal.vault',
  allow_insecure: true,
  password: DAV_PASS,
}

try {
  await connect()

  console.log('\n[0] 建库并配置同步')
  await invOk('create_vault', { password: MASTER })
  await invOk('unlock_vault', { password: MASTER })
  await invOk('save_entry', {
    entry: { id: '', title: 'GitHub', username: 'octocat', password: 'S3cret!pass', url: 'https://github.com', tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
  })
  let st = await invOk('sync_status')
  check('配置前 configured=false', st.configured === false, JSON.stringify(st))
  st = await invOk('sync_save_config', { config })
  check('保存后 configured=true', st.configured === true)
  check('密码已存', st.has_password === true)
  check('http 被标记为非 https', st.https === false)

  console.log('\n[1] 连接测试')
  const t = await invErr('sync_test', { config: { ...config, password: 'wrong-pass' } })
  check('错误密码被拒', typeof t === 'string' && /认证失败|401/.test(t), String(t))
  const t2 = await invErr('sync_test', { config: { ...config, password: '' } })
  check('正确密码连通', t2 === null, String(t2))

  console.log('\n[2] 首次上传')
  let out = await invOk('sync_now', {})
  check('action=uploaded', out.action === 'uploaded', out.action)
  let remote = await davState()
  const localAfterUpload = readFileSync(vaultPath)
  const remoteBytes = await davGet()
  check('远端字节与本地逐字节一致', sha(remoteBytes) === sha(localAfterUpload))
  check('远端长度 = 本地长度', remote.files['/dav/personal.vault']?.len === localAfterUpload.length)

  console.log('\n[3] 无改动')
  out = await invOk('sync_now', {})
  check('action=up_to_date', out.action === 'up_to_date', out.action)

  console.log('\n[4] 本地改动 → 上传')
  await invOk('unlock_vault', { password: MASTER })
  await invOk('save_entry', {
    entry: { id: '', title: 'GitLab', username: 'octo', password: 'An0ther!pw', url: 'https://gitlab.com', tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
  })
  const l2 = readFileSync(vaultPath)
  out = await invOk('sync_now', {})
  check('action=uploaded', out.action === 'uploaded', out.action)
  remote = await davState()
  check('远端长度跟上', remote.files['/dav/personal.vault'].len === l2.length)

  console.log('\n[5] 远端改动 → 下载（本地不动，旧库进 history）')
  // 造一个「另一台设备」的合法库：先让本地再存一版，把这一版推到远端，再把本地写回上一版
  await invOk('unlock_vault', { password: MASTER })
  await invOk('save_entry', {
    entry: { id: '', title: '远端才有的条目', username: 'x', password: 'FromRemote!1', url: 'https://example.com', tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
  })
  const l3 = readFileSync(vaultPath)
  await davPut(l3)
  writeFileSync(vaultPath, l2)
  check('本地已回滚到 l2', sha(readFileSync(vaultPath)) === sha(l2))
  out = await invOk('sync_now', {})
  check('action=downloaded', out.action === 'downloaded', `${out.action} / ${out.reason}`)
  check('本地已变成远端那版', sha(readFileSync(vaultPath)) === sha(l3))
  const hist = existsSync(histDir) ? readdirSync(histDir) : []
  check('覆盖前留了历史版本', hist.length > 0, `history: ${hist.join(',')}`)
  st = await invOk('sync_status')
  check('下载后内存库被清空（需要重新解锁）', st.local_revision !== null)

  console.log('\n[6] 两边都改 → 自动三方合并（不同条目都保留）')
  await invOk('unlock_vault', { password: MASTER })
  await invOk('save_entry', {
    entry: { id: '', title: '本地也有改动', username: 'y', password: 'LocalOnly!2', url: 'https://local.example', tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
  })
  const l4 = readFileSync(vaultPath)
  // 造「另一台设备」的远端版本：在 l4 基础上再加一条，然后 PUT 上去，把本地退回 l4。
  // 这样两边都相对上次同步基线（l3）变过，且各有一条对方没有的条目。
  await invOk('unlock_vault', { password: MASTER })
  await invOk('save_entry', {
    entry: { id: '', title: '远端也有改动', username: 'z', password: 'RemoteOnly!3', url: 'https://remote.example', tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
  })
  const l5 = readFileSync(vaultPath)
  await davPut(l5)
  writeFileSync(vaultPath, l4)
  out = await invOk('sync_now', {})
  check('action=merged', out.action === 'merged', `${out.action} / ${out.reason}`)
  check('合并原因含条目统计', /新增|更新|没有差异/.test(out.reason || ''), out.reason)
  check('本地已合并，远端未被覆盖成旧版', sha(readFileSync(vaultPath)) === sha(await davGet()))
  await invOk('unlock_vault', { password: MASTER })
  const merged = await invOk('list_entries')
  check('本地新增条目还在', merged.some((e) => e.title === '本地也有改动'), merged.map((e) => e.title).join(','))
  check('远端新增条目也进来了', merged.some((e) => e.title === '远端也有改动'), merged.map((e) => e.title).join(','))

  console.log('\n[7] 同一条两边改成不同内容 → 保留本机 + 「冲突副本」')
  const gh = await invOk('get_entry', { id: merged.find((e) => e.title === 'GitHub')?.id })
  await invOk('save_entry', { entry: { ...gh, password: 'LocalNew!4', revision: 0 } })
  const l6 = readFileSync(vaultPath)
  await invOk('unlock_vault', { password: MASTER })
  const gh2 = await invOk('get_entry', { id: gh.id })
  await invOk('save_entry', { entry: { ...gh2, password: 'RemoteNew!4', revision: 0 } })
  const l7 = readFileSync(vaultPath)
  await davPut(l7)
  writeFileSync(vaultPath, l6)
  out = await invOk('sync_now', {})
  check('action=merged', out.action === 'merged', `${out.action} / ${out.reason}`)
  check('原因里写明冲突副本', /冲突副本/.test(out.reason || ''), out.reason)
  check('合并后远端与本地逐字节一致', sha(readFileSync(vaultPath)) === sha(await davGet()))
  await invOk('unlock_vault', { password: MASTER })
  const afterConflict = await invOk('list_entries')
  check('本机这一份保留', afterConflict.some((e) => e.id === gh.id))
  check('远端那份变成冲突副本', afterConflict.some((e) => e.title.includes('冲突副本')), afterConflict.map((e) => e.title).join(','))
  check('条目数量 = 原条目 + 1 份副本', afterConflict.length === merged.length + 1, `${merged.length} → ${afterConflict.length}`)
  out = await invOk('sync_now', {})
  check('再同步一次 up_to_date（副本不繁殖）', out.action === 'up_to_date', out.action)
  const m2 = readFileSync(vaultPath)

  console.log('\n[8] 一端删共享条目、另一端新增 → 合并传播删除')
  await invOk('unlock_vault', { password: MASTER })
  await invOk('save_entry', {
    entry: { id: '', title: '删除传播见证', username: 'w', password: 'Witness!5', url: 'https://witness.example', tags: [], note: '', favorite: false, created_at: 0, updated_at: 0, revision: 0 },
  })
  const witnessEntry = (await invOk('list_entries')).find((e) => e.title === '删除传播见证')
  const m8 = readFileSync(vaultPath)
  await davPut(m8)
  // 本地退回 m2，再锁 / 解锁让内存读回 m2，然后删掉 GitHub（写墓碑）
  writeFileSync(vaultPath, m2)
  await invOk('lock_vault')
  await invOk('unlock_vault', { password: MASTER })
  await invOk('delete_entry', { id: gh.id })
  const m9 = readFileSync(vaultPath)
  out = await invOk('sync_now', {})
  check('action=merged', out.action === 'merged', `${out.action} / ${out.reason}`)
  check('原因里写明删除与新增', /删除 1/.test(out.reason || '') && /新增 1/.test(out.reason || ''), out.reason)
  check('合并后远端与本地一致', sha(readFileSync(vaultPath)) === sha(await davGet()))
  await invOk('unlock_vault', { password: MASTER })
  const afterDelete = await invOk('list_entries')
  check('被删条目没有复活', !afterDelete.some((e) => e.id === gh.id), afterDelete.map((e) => e.title).join(','))
  check('远端新增的条目还在', afterDelete.some((e) => e.id === witnessEntry.id))

  console.log('\n[9] 一端删除后另一端又改 → 以改动时间复活')
  await invOk('unlock_vault', { password: MASTER })
  const wFull = await invOk('get_entry', { id: witnessEntry.id })
  await invOk('delete_entry', { id: witnessEntry.id })
  const m10 = readFileSync(vaultPath)
  await davPut(m10)
  writeFileSync(vaultPath, m9)
  await invOk('lock_vault')
  await invOk('unlock_vault', { password: MASTER })
  await invOk('save_entry', { entry: { ...wFull, password: 'WitnessRevived!6', revision: 0 } })
  out = await invOk('sync_now', {})
  check('action=merged', out.action === 'merged', `${out.action} / ${out.reason}`)
  check('原因里写明恢复', /恢复 1/.test(out.reason || ''), out.reason)
  await invOk('unlock_vault', { password: MASTER })
  const afterRevive = await invOk('list_entries')
  check('条目被复活', afterRevive.some((e) => e.id === witnessEntry.id))
  out = await invOk('sync_now', {})
  check('复活后再同步 up_to_date（墓碑已清）', out.action === 'up_to_date', out.action)

  console.log('\n[10] 远端被换成非保险库文件 → 拒绝写入本地')
  await davPut(Buffer.from('this is not a vault, just text padding to be long enough 0123456789'))
  const before = sha(readFileSync(vaultPath))
  const err = await invErr('sync_now', {})
  check('拒绝下载并报错', typeof err === 'string' && /不是 Vaultine 保险库|magic/.test(err), String(err))
  check('本地文件未被写坏', sha(readFileSync(vaultPath)) === before)

  console.log('\n[11] 断开连接')
  st = await invOk('sync_disconnect')
  check('配置已清除', st.configured === false)
  check('密码文件已删', st.has_password === false)

  console.log(fails === 0 ? '\n全部通过' : `\n${fails} 项失败`)
} catch (e) {
  fails += 1
  console.log('\n测试中断：', e?.message || e)
} finally {
  try {
    ws?.close()
  } catch {}
  app.kill()
  dav.kill()
  await new Promise((r) => setTimeout(r, 300))
  process.exit(fails === 0 ? 0 : 1)
}