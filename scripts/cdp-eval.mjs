// 对运行中的 WebView2 执行一段 JS，打印结果。
// 用法：node cdp-eval.mjs "<js 表达式>" [port]
const port = process.argv[3] || process.env.CDP_PORT || '9334'
const expr = process.argv[2]
if (!expr) {
  console.error('缺少表达式')
  process.exit(1)
}
const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()
const page = list.find((t) => t.type === 'page')
if (!page) {
  console.error('没有可用的 target:', JSON.stringify(list.map((t) => t.type + ' ' + t.url)))
  process.exit(2)
}
console.log('target:', page.url)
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
const res = await send('Runtime.evaluate', {
  expression: expr,
  awaitPromise: true,
  returnByValue: true,
})
if (res.result?.exceptionDetails) {
  console.log('EXCEPTION:', JSON.stringify(res.result.exceptionDetails.exception?.description || res.result.exceptionDetails))
} else {
  console.log('RESULT:', JSON.stringify(res.result?.result?.value))
}
ws.close()
process.exit(0)