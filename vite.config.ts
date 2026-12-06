import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// Tauri 开发时前端固定 5173 端口，构建产物统一出 dist/
export default defineConfig({
  plugins: [react()],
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