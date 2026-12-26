import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1450, strictPort: true, watch: { ignored: ['**/src-tauri/**', '**/core/**', '**/target/**'] } },
});
