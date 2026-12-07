// 截「关于」区块（demo 模式，前端独立可跑）
// 用法：先起 npm run preview（4173），再 msedge --remote-debugging-port=9355，
// 然后 node scripts/shot-about.mjs <outDir>
import { writeFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'

const outDir = process.argv[2] || '.'
const port = process.env.CDP_PORT || '9355'
mkdirSync(outDir, { recursive: true })
const t0 = Date.now()
const log = (...a) => console.log(`[${Date.now() - t0}ms]`, ...a)
setTimeout(() => { log('TIMEOUT'); process.exit(2) }, 120000)

const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = list.find((t) => t.type === 'page' && t.url.includes('127.0.0.1:4173'))
if (!page) { log('no page', JSON.stringify(list.map((t) => t.url))); process.exit(1) }

const ws = new WebSocket(page.webSocketDebuggerUrl)
let id = 0
const pending = new Map()
const send = (method, params = {}) =>
  new Promise((resolve) => {
    const msgId = ++id
    pending.set(msgId, resolve)
    ws.send(JSON.stringify({ id: msgId, method, params }))
  })
ws.onmessage = (ev) => {
  const m = JSON.parse(ev.data)
  if (m.id && pending.has(m.id)) { pending.get(m.id)(m); pending.delete(m.id) }
}
await new Promise((r) => (ws.onopen = r))
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
const js = async (e) => {
  const r = await send('Runtime.evaluate', { expression: e, returnByValue: true, awaitPromise: true })
  if (r.result?.exceptionDetails) return 'EXC: ' + JSON.stringify(r.result.exceptionDetails.exception?.description || '').slice(0, 160)
  return r.result?.result?.value
}

await send('Page.enable')
await send('Emulation.setDeviceMetricsOverride', { width: 900, height: 820, deviceScaleFactor: 1, mobile: false })
await send('Page.navigate', { url: 'http://127.0.0.1:4173/?t=' + Date.now() })
await wait(3000)

// 先截锁屏：看页脚版本号有没有挤坏排版
const lockShot = await send('Page.captureScreenshot', { format: 'png' })
if (lockShot.result?.data) {
  writeFileSync(join(outDir, 'lock-foot.png'), Buffer.from(lockShot.result.data, 'base64'))
  log('saved lock-foot.png')
}

log('unlock:', await js(`(() => {
  const input = document.querySelector('.pw-wrap input');
  if (!input) return 'no-input:' + location.href;
  Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set.call(input, 'demo1234');
  input.dispatchEvent(new Event('input', { bubbles: true }));
  document.querySelector('.lock-btn').click();
  return 'ok';
})()`))
await wait(1800)

log('settings:', await js(`(() => {
  const b = document.querySelector('.icon-btn[title^="安全设置"]');
  if (!b) return 'no-btn:' + document.body.innerText.slice(0, 80);
  b.click();
  return 'ok';
})()`))
await wait(1200)

log('scroll:', await js(`(() => {
  const s = document.createElement('style');
  s.textContent = '*,*::before,*::after{animation:none!important;transition:none!important}';
  document.head.appendChild(s);
  const card = document.querySelector('.modal-card');
  if (!card) return 'no-card';
  card.scrollTop = card.scrollHeight;
  return card.scrollTop + '/' + card.scrollHeight + ' client=' + card.clientHeight;
})()`))
await wait(700)

const rect = await js(`(() => {
  const c = document.querySelector('.modal-card').getBoundingClientRect();
  return [c.x, c.y, c.width, c.height];
})()`)
log('rect', JSON.stringify(rect))

const shot = await send('Page.captureScreenshot', {
  format: 'png',
  clip: { x: rect[0], y: rect[1], width: rect[2], height: rect[3], scale: 1 },
})
if (!shot.result?.data) { log('NO_DATA', JSON.stringify(shot).slice(0, 300)); process.exit(3) }
const out = join(outDir, 'settings-about.png')
writeFileSync(out, Buffer.from(shot.result.data, 'base64'))
log('saved', out)
process.exit(0)