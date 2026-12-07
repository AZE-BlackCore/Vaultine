// 截「密码健康」页：demo 解锁 → 点侧栏 → 截全页 → 触发泄露比对 → 再截一张
// 用法：先 npm run preview（4173）+ msedge --remote-debugging-port=9356
import { writeFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'

const outDir = process.argv[2] || '.'
const port = process.env.CDP_PORT || '9356'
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
  if (r.result?.exceptionDetails) return 'EXC: ' + JSON.stringify(r.result.exceptionDetails.exception?.description || '').slice(0, 200)
  return r.result?.result?.value
}

await send('Page.enable')
await send('Emulation.setDeviceMetricsOverride', { width: 1180, height: 860, deviceScaleFactor: 1, mobile: false })
await send('Page.navigate', { url: 'http://127.0.0.1:4173/?t=' + Date.now() })
await wait(3000)

log('unlock:', await js(`(() => {
  const input = document.querySelector('.pw-wrap input');
  if (!input) return 'no-input';
  Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set.call(input, 'demo1234');
  input.dispatchEvent(new Event('input', { bubbles: true }));
  document.querySelector('.lock-btn').click();
  return 'ok';
})()`))
await wait(1800)

log('nav:', await js(`(() => {
  const item = [...document.querySelectorAll('.nav-item')].find((n) => n.textContent.includes('密码健康'));
  if (!item) return 'no-nav';
  item.click();
  return 'ok';
})()`))
await wait(1200)

await js(`(() => {
  const s = document.createElement('style');
  s.textContent = '*,*::before,*::after{animation:none!important;transition:none!important}';
  document.head.appendChild(s);
  document.querySelector('.view')?.scrollTo?.(0, 0);
  return 1;
})()`)
await wait(400)

const shot1 = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true })
writeFileSync(join(outDir, 'health-overview.png'), Buffer.from(shot1.result.data, 'base64'))
log('saved health-overview.png')

log('breach:', await js(`(() => {
  const b = [...document.querySelectorAll('button')].find((x) => x.textContent.includes('检查是否出现在泄露库'));
  if (!b) return 'no-btn';
  b.click();
  return 'ok';
})()`))
await wait(1500)

// 滚到页面底部看比对结果
await js(`(() => { const v = document.querySelector('.view'); if (v) v.scrollTop = v.scrollHeight; window.scrollTo(0, 99999); return 1 })()`)
await wait(500)
const shot2 = await send('Page.captureScreenshot', { format: 'png' })
writeFileSync(join(outDir, 'health-breach.png'), Buffer.from(shot2.result.data, 'base64'))
log('saved health-breach.png')
process.exit(0)