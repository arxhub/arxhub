import { createVueConfig } from '@arxhub/toolchain-vite'
import { defineConfig } from 'vite'

export default defineConfig((env) =>
  createVueConfig(__dirname, env, {
    entries: ['src/index.ts', 'src/manifest.ts', 'src/ui.ts'],
    external: ['@arxhub/core', '@arxhub/config', '@arxhub/i18n', '@arxhub/plugin-settings', '@arxhub/uikit', 'vue'],
  }),
)
