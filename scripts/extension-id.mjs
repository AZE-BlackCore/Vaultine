// 从 extension/manifest.json 的 key 反推扩展 ID。
//
// 浏览器算 ID 的方式是：SHA-256(公钥 DER) → 取前 16 字节 → 每个半字节 0–15 映射成 a–p。
// manifest 里写了 key，ID 就不再随目录路径变化，这个脚本把结果打出来，方便：
//   1) 打包/发布时核对 ID 有没有变；
//   2) 用户不用打开 chrome://extensions 也能知道该往桌面端填什么。
//
// 用法：node scripts/extension-id.mjs
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { dirname, join } from 'node:path'

const root = join(dirname(fileURLToPath(import.meta.url)), '..')
const manifest = JSON.parse(readFileSync(join(root, 'extension', 'manifest.json'), 'utf8'))

if (!manifest.key) {
  console.error('extension/manifest.json 里没有 key：这个扩展的 ID 会随加载目录变化。')
  console.error('修法：生成一对 RSA 公钥，把 DER 的 Base64 写进 key 字段（见 docs/05-开发与构建.md）。')
  process.exit(1)
}

const der = Buffer.from(manifest.key, 'base64')
if (der.length === 0) {
  console.error('manifest.key 不是合法 Base64')
  process.exit(1)
}
const digest = createHash('sha256').update(der).digest()
let id = ''
for (const byte of digest.subarray(0, 16)) {
  id += String.fromCharCode(97 + (byte >> 4)) + String.fromCharCode(97 + (byte & 0x0f))
}
console.log(id)