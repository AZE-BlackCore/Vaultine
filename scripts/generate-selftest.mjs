// 生成密码的端到端实测：真跑桌面端 + 真跑 vaultine-bridge.exe，走完整的 native messaging 帧。
//
// 验证的是「扩展能不能在注册页拿到一个强密码」这条链路：
//   帧格式 → bridge → 命名管道 → 主进程 → vault_core::generator → 回包。
// 单测覆盖生成算法本身（长度、字符集、拒绝采样），这里覆盖的是接起来之后的行为——
// 尤其是「保险库没解锁时也能生成」和「参数缺省时有确定默认值」这两条。
//
// 用法：node scripts/generate-selftest.mjs
// 前提：debug 版 vaultine.exe 与 vaultine-bridge.exe 已构建在 build-debug\target\debug\

import { spawn, execFileSync } from 'node:child_process'
import { existsSync, rmSync, mkdirSync } from 'node:fs'
import { resolve, dirname, join } from 'node:path'
import { homedir } from 'node:os'

const root = resolve(dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')), '..')
const exe = resolve(root, 'build-debug/target/debug/vaultine.exe')
const bridge = resolve(root, 'build-debug/target/debug/vaultine-bridge.exe')
const tmpDir = resolve(root, 'build-debug/tmpvault')
const vaultPath = resolve(tmpDir, 'gen-test.vault')

const UPPER = 'ABCDEFGHJKLMNPQRSTUVWXYZ'
const LOWER = 'abcdefghijkmnopqrstuvwxyz'
const DIGITS = '23456789'
const SYMBOLS = '!@#$%^&*()-_=+[]{}:,.?'
const ALL = UPPER + LOWER + DIGITS + SYMBOLS

for (const p of [exe, bridge]) {
  if (!existsSync(p)) {
    console.error('找不到构建产物：', p)
    process.exit(1)
  }
}
mkdirSync(tmpDir, { recursive: true })
// 故意不建库：桌面端会停在「创建主密码」界面，保险库处于未加载状态。
// 生成功能必须在这种情况下可用，否则用户在注册页生成密码前还得先建库/解锁。
for (const f of [vaultPath, vaultPath + '.bak']) rmSync(f, { force: true })

let fails = 0
function check(name, ok, detail = '') {
  if (ok) console.log(`  ok   ${name}`)
  else {
    fails += 1
    console.log(`  FAIL ${name} ${detail}`)
  }
}

const tokenPath = join(process.env.LOCALAPPDATA || join(homedir(), 'AppData/Local'), 'Vaultine', 'bridge.token')

// ---------------------------------------------------------------- 起桌面端
const app = spawn(exe, [], {
  env: { ...process.env, VAULTINE_VAULT_PATH: vaultPath },
  stdio: ['ignore', 'pipe', 'pipe'],
})
app.stderr.on('data', (d) => process.stderr.write(`[app] ${d}`))

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

// 桌面端启动后才会写 token；token 出现即说明桥服务已就绪
for (let i = 0; i < 100 && !existsSync(tokenPath); i += 1) await sleep(200)
if (!existsSync(tokenPath)) {
  console.error('桌面端没有写出 bridge.token，桥未启动')
  app.kill()
  process.exit(1)
}

// ---------------------------------------------------------------- 起 bridge
const host = spawn(bridge, [], { stdio: ['pipe', 'pipe', 'pipe'] })
host.stderr.on('data', (d) => process.stderr.write(`[bridge] ${d}`))

let buffer = Buffer.alloc(0)
const pending = []
host.stdout.on('data', (chunk) => {
  buffer = Buffer.concat([buffer, chunk])
  while (buffer.length >= 4) {
    const len = buffer.readUInt32LE(0)
    if (buffer.length < 4 + len) break
    const body = buffer.subarray(4, 4 + len).toString('utf8')
    buffer = buffer.subarray(4 + len)
    pending.shift()?.(body)
  }
})

let seq = 0
async function call(op) {
  seq += 1
  const req = { id: `g${seq}`, ...op }
  const body = Buffer.from(JSON.stringify(req), 'utf8')
  const head = Buffer.alloc(4)
  head.writeUInt32LE(body.length, 0)

  const got = new Promise((r) => pending.push(r))
  host.stdin.write(Buffer.concat([head, body]))
  const timeout = new Promise((r) => setTimeout(() => r('{"timeout":true}'), 15000))
  return JSON.parse(await Promise.race([got, timeout]))
}

// ---------------------------------------------------------------- 断言
console.log('生成密码（端到端）')

const d = await call({ op: 'generate', url: 'https://example.com/signup' })
check('未解锁也能生成', d.ok === true, JSON.stringify(d))
check('默认长度 20', d.data?.length === 20, `length=${d.data?.length}`)
check(
  '默认密码只含合法字符',
  typeof d.data?.password === 'string' && [...d.data.password].every((c) => ALL.includes(c)),
  d.data?.password,
)
check(
  '不含易混字符 I O l 0 1',
  typeof d.data?.password === 'string' && !/[IOl01]/.test(d.data.password),
  d.data?.password,
)
check('默认字符池 79 种', d.data?.pool === 79, `pool=${d.data?.pool}`)
check('熵估算约 126 bit', Number(d.data?.bits) === 126, `bits=${d.data?.bits}`)

const short = await call({ op: 'generate', length: 8, url: 'https://example.com' })
check('length=8 生效', short.data?.length === 8, `length=${short.data?.length}`)

const long = await call({ op: 'generate', length: 128, url: 'https://example.com' })
check('length=128 生效', long.data?.length === 128, `length=${long.data?.length}`)

const clampHigh = await call({ op: 'generate', length: 500, url: 'https://example.com' })
check('超上限被夹到 128 而不是报错', clampHigh.ok && clampHigh.data?.length === 128, `length=${clampHigh.data?.length}`)

const clampLow = await call({ op: 'generate', length: 3, url: 'https://example.com' })
check('低于下限被夹到 8', clampLow.ok && clampLow.data?.length === 8, `length=${clampLow.data?.length}`)

const digitsOnly = await call({
  op: 'generate',
  length: 16,
  upper: false,
  lower: false,
  digits: true,
  symbols: false,
  url: 'https://example.com',
})
check(
  '只勾数字时全是数字',
  digitsOnly.ok && [...digitsOnly.data.password].every((c) => DIGITS.includes(c)),
  digitsOnly.data?.password,
)

const symbolsOnly = await call({
  op: 'generate',
  length: 16,
  upper: false,
  lower: false,
  digits: false,
  symbols: true,
  url: 'https://example.com',
})
check(
  '只勾符号时全是符号',
  symbolsOnly.ok && [...symbolsOnly.data.password].every((c) => SYMBOLS.includes(c)),
  symbolsOnly.data?.password,
)

const noneOn = await call({
  op: 'generate',
  length: 12,
  upper: false,
  lower: false,
  digits: false,
  symbols: false,
  url: 'https://example.com',
})
check(
  '四类全关回退到小写而不是空密码',
  noneOn.ok && noneOn.data.pool === LOWER.length && [...noneOn.data.password].every((c) => LOWER.includes(c)),
  noneOn.data?.password,
)

const a = await call({ op: 'generate', url: 'https://example.com' })
const b = await call({ op: 'generate', url: 'https://example.com' })
check('连续两次结果不同', a.data?.password !== b.data?.password, `${a.data?.password} / ${b.data?.password}`)

const noUrl = await call({ op: 'generate' })
check('完全不带参数（含 url）也能生成', noUrl.ok && noUrl.data?.length === 20, JSON.stringify(noUrl))

const weirdUrl = await call({ op: 'generate', url: 'chrome://extensions' })
check('非 http 页面也能生成（注册页可能是别的协议）', weirdUrl.ok === true, JSON.stringify(weirdUrl))

// 限速：换一个从没出现过的 origin，刷到配额之外
let limited = null
for (let i = 0; i < 62 && !limited; i += 1) {
  const r = await call({ op: 'generate', url: 'https://burst.test' })
  if (!r.ok) limited = r
}
check('同一 origin 刷 60 次后被限速', limited?.error?.code === 'rate_limited', JSON.stringify(limited))

// 填充分开的配额：生成刷爆了不该影响填充（这里填充会因为未解锁失败，但错误码必须是 locked）
const fillAfterBurst = await call({ op: 'fill', url: 'https://burst.test', entry_id: 'x' })
check(
  '生成被限速不影响填充的独立配额',
  fillAfterBurst.error?.code === 'locked',
  JSON.stringify(fillAfterBurst),
)

// ---------------------------------------------------------------- 收尾
host.stdin.end()
host.kill()
try {
  // 桌面端是单实例的，测试自己起的这个要清掉，否则后面的人工验证会被它顶住
  execFileSync('taskkill', ['/PID', String(app.pid), '/T', '/F'], { stdio: 'ignore' })
} catch {
  app.kill()
}
for (const f of [vaultPath, vaultPath + '.bak']) rmSync(f, { force: true })

console.log(fails === 0 ? '\n全部通过' : `\n${fails} 项失败`)
process.exit(fails === 0 ? 0 : 1)