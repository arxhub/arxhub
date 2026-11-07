import { createVueConfig } from '@arxhub/toolchain-vite'
import { defineConfig } from 'vite'

export default defineConfig((env) =>
  createVueConfig(__dirname, env, {
    entries: ['src/index.ts', 'src/manifest.ts', 'src/ui.ts'],
    external: [
      '@arxhub/core',
      '@arxhub/errors',
      '@arxhub/i18n',
      '@arxhub/logger',
      '@arxhub/path',
      '@arxhub/plugin-shell',
      '@arxhub/uikit',
      '@arxhub/vfs',
      'dayjs',
      'vue',
    ],
  }),
)
