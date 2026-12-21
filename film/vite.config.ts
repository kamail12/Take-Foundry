import { defineConfig } from 'vite'
export default defineConfig({
  build: {
    outDir: 'dist/scene',
    lib: {
      entry: 'film/scene.ts',
      name: 'Sea',
      formats: ['iife'],
      fileName: () => 'sea.js',
    },
  },
})
