import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { readFileSync } from 'node:fs'

// 界面上的版本号不能在 TS 里写死：写死就会出现「代码 0.1.0、界面 0.0.9」这种对不上的情况。
// 构建时从 package.json 读一次注入，和 tauri.conf.json / Cargo.toml 三处对齐（见 README 发布约定）。
const pkg = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf-8')) as { version: string }
const now = new Date()
const buildStamp = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`

// Tauri 开发时前端固定 5173 端口，构建产物统一出 dist/
export default defineConfig({
  plugins: [react()],
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
    __APP_BUILD__: JSON.stringify(buildStamp),
  },
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    host: '127.0.0.1',
    watch: {
      ignored: ['**/src-tauri/**', '**/crates/**', '**/build*/**', '**/release/**'],
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'chrome105',
    sourcemap: false,
  },
})