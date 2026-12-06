// 对运行中的 WebView2（debug 版，临时库）走一遍「建库 → 解锁 → 打开安全设置」并截图。
// 用法：node shot-hello.mjs [port] [out.png]
import { writeFileSync } from 'node:fs'

const port = process.argv[2] || '9340'
const out = process.argv[3] || 'build-debug/hello-settings.png'

const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = list.find((t) => t.type === 'page')
if (!page) {
  console.error('没有可用的 target:', JSON.stringify(list.map((t) => t.type)))
  process.exit(2)
}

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
  if (m.id && pending.has(m.id)) {
    pending.get(m.id)(m)
    pending.delete(m.id)
  }
}
await new Promise((r) => (ws.onopen = r))

const evalJs = async (expression) => {
  const res = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
  if (res.result?.exceptionDetails) {
    return { error: res.result.exceptionDetails.exception?.description || 'exception' }
  }
  return { value: res.result?.result?.value }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

// 1) 锁屏：建库或解锁（走真实 UI，受控组件必须用原生 setter 再派发 input）
const step1 = await evalJs(`(async () => {
  const setVal = (el, v) => {
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
    setter.call(el, v)
    el.dispatchEvent(new Event('input', { bubbles: true }))
  }
  const input = document.querySelector('.lock .pw-wrap input')
  if (!input) return 'no-lock-input（可能已经解锁）'
  setVal(input, 'TestMaster#2026')
  await new Promise((r) => setTimeout(r, 120))
  const btn = document.querySelector('.lock .lock-btn')
  if (!btn) return 'no-lock-btn'
  btn.click()
  return 'clicked:' + btn.textContent.trim()
})()`)
console.log('lock:', JSON.stringify(step1))

await sleep(2500)

// 2) 打开安全设置
const step2 = await evalJs(`(() => {
  const btn = [...document.querySelectorAll('.topbar .icon-btn')].find((b) => (b.title || '').startsWith('安全设置'))
  if (!btn) return 'no-settings-btn'
  btn.click()
  return 'clicked'
})()`)
console.log('settings:', JSON.stringify(step2))

await sleep(1200)

// 3) 滚到 Hello 区块并截图
const step3 = await evalJs(`(() => {
  const label = [...document.querySelectorAll('.set-label span')].find((s) => s.textContent.includes('Windows Hello'))
  if (!label) return 'no-hello-block'
  const block = label.closest('.set-block')
  block.scrollIntoView({ block: 'center' })
  return block.innerText.replace(/\\s+/g, ' ').slice(0, 400)
})()`)
console.log('hello-block:', JSON.stringify(step3))

await sleep(500)
const shot = await send('Page.captureScreenshot', { format: 'png' })
if (!shot.result?.data) {
  console.error('截图失败:', JSON.stringify(shot).slice(0, 300))
  process.exit(3)
}
writeFileSync(out, Buffer.from(shot.result.data, 'base64'))
console.log('saved:', out)
ws.close()
process.exit(0)