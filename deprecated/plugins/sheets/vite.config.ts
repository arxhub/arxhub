import { createVueConfig } from '@arxhub/toolchain-vite'
import { defineConfig } from 'vite'

export default defineConfig((env) =>
  createVueConfig(__dirname, env, {
    entries: ['src/index.ts', 'src/manifest.ts', 'src/ui.ts'],
    external: [
      '@arxhub/core',
      '@arxhub/errors',
      '@arxhub/i18n',
      '@arxhub/plugin-diff',
      '@arxhub/plugin-diff/ui',
      '@arxhub/plugin-explorer/ui',
      '@arxhub/plugin-explorer',
      '@arxhub/plugin-editor/ui',
      '@arxhub/plugin-editor',
      '@arxhub/plugin-hotkeys',
      '@arxhub/plugin-hotkeys/ui',
      '@arxhub/plugin-documents',
      '@arxhub/plugin-documents/ui',
      '@arxhub/plugin-panels',
      '@arxhub/plugin-panels/ui',
      '@arxhub/plugin-repository',
      '@arxhub/plugin-search',
      '@arxhub/sql',
      '@arxhub/plugin-shell',
      '@arxhub/plugin-shell/ui',
      '@arxhub/stdlib/scheduling/debounced-task',
      '@arxhub/uikit/core',
      '@arxhub/uikit/hooks',
      '@arxhub/vfs',
    ],
  }),
)
