import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { readFileSync } from 'node:fs'

// The installer's version (src-tauri/tauri.conf.json) is the one the About dialog shows.
const { version } = JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'))

export default defineConfig({
  plugins: [react()],
  define: { __APP_VERSION__: JSON.stringify(version) },
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
  },
  build: {
    target: 'chrome110',
    outDir: 'dist',
    emptyOutDir: true,
    // remote.html: the page a helper opens on another computer (served by src-tauri/src/remote.rs).
    rollupOptions: { input: { main: 'index.html', remote: 'remote.html' } },
  },
})
