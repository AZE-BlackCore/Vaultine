// 截「新建条目」界面（分步日志版）
import { writeFileSync } from 'node:fs'
const out = process.argv[2] || 'repro.png'
const W = Number(process.argv[3] || 1180)
const H = Number(process.argv[4] || 760)
const t0 = Date.now()
const log = (...a) => console.log(`[${Date.now() - t0}ms]`, ...a)
setTimeout(() => { log('TIMEOUT'); process.exit(2) }, 100000)

const list = await (await fetch(`http://127.0.0.1:${process.env.CDP_PORT || 9333}/json/list`)).json()
const page = list.find((t) => t.type === 'page' && t.url === 'about:blank') || list.find((t) => t.type === 'page' && t.url.includes('127.0.0.1'))
log('target', page.url)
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
log('ws open')
const wait = (ms) => new Promise((r) => setTimeout(r, ms))
const js = async (e) => { const r = await send('Runtime.evaluate', { expression: e, returnByValue: true, awaitPromise: true }); return r.result?.result?.value }

await send('Page.enable'); log('page enabled')
if (!process.env.NO_METRICS) { await send('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 1, mobile: false }); log('metrics override', W, H) }
const nav = await send('Page.navigate', { url: 'http://127.0.0.1:4173/?t=' + Date.now() })
log('navigate sent', JSON.stringify(nav.result || nav).slice(0, 120))
await wait(3000)
log('unlock:', await js(`(() => {
  const input = document.querySelector('.pw-wrap input');
  if (!input) return 'no-input:' + location.href;
  Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set.call(input, 'demo1234');
  input.dispatchEvent(new Event('input', { bubbles: true }));
  document.querySelector('.lock-btn').click();
  return 'ok';
})()`))
await wait(1800)
log('new:', await js(`(() => { const b=[...document.querySelectorAll('button')].find(x=>x.textContent.includes('新建条目')); if(!b) return 'no-btn:'+document.body.innerText.slice(0,80); b.click(); return 'ok'; })()`))
await wait(1500)
log('freeze animations:', await js(`(() => {
  const s = document.createElement('style');
  s.textContent = '*,*::before,*::after{animation:none!important;transition:none!important}';
  document.head.appendChild(s);
  return innerWidth + 'x' + innerHeight;
})()`))
await wait(600)
log('shot...')
const shot = await send('Page.captureScreenshot', { format: 'png' })
if (!shot.result?.data) { log('NO_DATA', JSON.stringify(shot).slice(0, 300)); process.exit(3) }
writeFileSync(out, Buffer.from(shot.result.data, 'base64'))
log('saved', out)
process.exit(0)