import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
  build: { target: 'es2022' },
  server: { proxy: { '/api': { target: process.env.API ?? 'http://127.0.0.1:8097', changeOrigin: true } } },
})
