import type { StorybookConfig } from '@storybook/vue3-vite'
import vue from '@vitejs/plugin-vue'
import { mergeConfig } from 'vite'
import { localReviewPlugin } from '../review/server.ts'

const config: StorybookConfig = {
  framework: { name: '@storybook/vue3-vite', options: { docgen: false } },
  stories: ['../src/**/*.stories.ts'],
  core: { disableTelemetry: true },
  viteFinal: (config) => mergeConfig(config, { plugins: [vue(), localReviewPlugin()] }),
}

export default config
