// 截「浏览器插件（native host）」区块：注册前 + 注册后各一张
// 用法：先起 npm run preview（4173），再 msedge --remote-debugging-port=9357，
// 然后 node scripts/shot-native-host.mjs <outDir>
import { writeFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'

const outDir = process.argv[2] || '.'
const port = process.env.CDP_PORT || '9357'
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

// 区块定位：设置弹窗里含「浏览器插件」标题那一块
const blockRect = `(() => {
  const blocks = [...document.querySelectorAll('.set-block')];
  const b = blocks.find((el) => el.textContent.includes('浏览器插件'));
  if (!b) return null;
  const card = document.querySelector('.modal-card');
  // 用 rect 差值滚，而不是 offsetTop：.modal-card 不是定位祖先，offsetTop 是页面坐标，
  // 拿它当 scrollTop 会直接滚到底，区块标题被切在可视区外。
  const c0 = card.getBoundingClientRect();
  const r0 = b.getBoundingClientRect();
  card.scrollTop += (r0.top - c0.top) - 26;
  const r = b.getBoundingClientRect();
  const c = card.getBoundingClientRect();
  const top = Math.max(c.y + 4, r.y - 4);
  const height = Math.min(r.bottom + 4 - top, c.bottom - 4 - top);
  return [c.x + 6, top, c.width - 12, height];
})()`

await send('Page.enable')
await send('Emulation.setDeviceMetricsOverride', { width: 900, height: 900, deviceScaleFactor: 1, mobile: false })
await send('Page.navigate', { url: 'http://127.0.0.1:4173/?t=' + Date.now() })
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

log('settings:', await js(`(() => {
  const b = document.querySelector('.icon-btn[title^="安全设置"]');
  if (!b) return 'no-btn:' + document.body.innerText.slice(0, 80);
  b.click();
  return 'ok';
})()`))
await wait(1200)

// 关掉动画，避免截到过渡中的半透明状态
await js(`(() => {
  const s = document.createElement('style');
  s.textContent = '*,*::before,*::after{animation:none!important;transition:none!important}';
  document.head.appendChild(s);
  return 'ok';
})()`)

const shoot = async (name) => {
  const rect = await js(blockRect)
  if (!rect) { log('no block'); process.exit(3) }
  await wait(400)
  const shot = await send('Page.captureScreenshot', {
    format: 'png',
    clip: { x: rect[0], y: rect[1], width: rect[2], height: rect[3], scale: 1 },
  })
  if (!shot.result?.data) { log('NO_DATA', JSON.stringify(shot).slice(0, 300)); process.exit(4) }
  const out = join(outDir, name)
  writeFileSync(out, Buffer.from(shot.result.data, 'base64'))
  log('saved', out)
}

await shoot('native-host-empty.png')

// 演示场景：Chrome 填用户那条 ID，用「一键复制到另外两个」铺开，
// 再把 Chromium 改成另一条（模拟商店版 / 另一份副本装的扩展 ID 不同），
// 注册后应看到「已放行 2 个 ID」——去重和「三个浏览器共用一个客户端」都在这一张图里。
const block = `[...document.querySelectorAll('.set-block')].find((el) => el.textContent.includes('浏览器插件'))`
const setVal = (el, v) => `(() => {
  const input = ${el};
  Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set.call(input, ${JSON.stringify(v)});
  input.dispatchEvent(new Event('input', { bubbles: true }));
  return 'ok';
})()`

log('fill-chrome:', await js(setVal(`${block}.querySelector('input')`, 'dggaikhafaceoibpmelilekelkebibee')))
await wait(300)

log('copy-all:', await js(`(() => {
  const btn = ${block}.querySelector('.link-btn');
  if (!btn) return 'no-btn';
  btn.click();
  return 'clicked';
})()`))
await wait(300)

log('fill-chromium:', await js(setVal(`${block}.querySelectorAll('input')[2]`, 'abcdefghijklmnopabcdefghijklmnop')))
await wait(400)

log('register:', await js(`(() => {
  const btn = ${block}.querySelector('.lock-btn');
  if (!btn) return 'no-btn';
  btn.click();
  return 'clicked';
})()`))
await wait(900)

await shoot('native-host-registered.png')
process.exit(0)