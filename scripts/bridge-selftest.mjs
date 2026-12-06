// 模拟 Chrome 的 Native Messaging 行为，直接跟 vaultine-bridge.exe 对话。
//
// 用途：扩展还没写好之前先验证整条链路（帧格式 → bridge → 命名管道 → 主进程 → 回包）。
// 用法：node scripts/bridge-selftest.mjs <bridge.exe> <请求 JSON 数组>
// 例：  node scripts/bridge-selftest.mjs build-debug/target/debug/vaultine-bridge.exe '[{"id":"1","op":"ping"}]'

import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';

const [, , bridgePath, requestsJson] = process.argv;
if (!bridgePath || !requestsJson) {
  console.error('用法: node bridge-selftest.mjs <bridge.exe> <请求 JSON 数组>');
  process.exit(2);
}

const requests = requestsJson.startsWith('@')
  ? JSON.parse(readFileSync(requestsJson.slice(1), 'utf8'))
  : JSON.parse(requestsJson);

const child = spawn(bridgePath, [], { stdio: ['pipe', 'pipe', 'pipe'] });

child.stderr.on('data', (d) => process.stderr.write(`[bridge stderr] ${d}`));

let buffer = Buffer.alloc(0);
const pending = [];

child.stdout.on('data', (chunk) => {
  buffer = Buffer.concat([buffer, chunk]);
  while (buffer.length >= 4) {
    const len = buffer.readUInt32LE(0);
    if (buffer.length < 4 + len) break;
    const body = buffer.subarray(4, 4 + len).toString('utf8');
    buffer = buffer.subarray(4 + len);
    pending.shift()?.(body);
  }
});

function writeFrame(obj) {
  const body = Buffer.from(JSON.stringify(obj), 'utf8');
  const head = Buffer.alloc(4);
  head.writeUInt32LE(body.length, 0);
  child.stdin.write(Buffer.concat([head, body]));
}

function readOne() {
  return new Promise((resolve) => pending.push(resolve));
}

let failed = 0;
for (const req of requests) {
  const wait = readOne();
  writeFrame(req);
  // 单条最多等 70 秒：save 需要人在桌面端点确认，超时留够余量
  const timeout = new Promise((r) => setTimeout(() => r('{"timeout":true}'), 70000));
  const raw = await Promise.race([wait, timeout]);
  let parsed;
  try {
    parsed = JSON.parse(raw);
  } catch {
    parsed = { parse_error: raw };
  }
  if (req.id === 'save') {
    // 保存请求会把确认框推到桌面端，这里不判失败，只打印
    console.log(`# ${req.id} ${req.op} -> ${JSON.stringify(parsed)}`);
  } else if (parsed.ok === false && req.op !== 'fill_mismatch') {
    failed += 1;
    console.log(`# ${req.id} ${req.op} -> ${JSON.stringify(parsed)}`);
  } else {
    console.log(`# ${req.id} ${req.op} -> ${JSON.stringify(parsed)}`);
  }
}

child.stdin.end();
child.kill();
process.exit(failed > 0 ? 1 : 0);