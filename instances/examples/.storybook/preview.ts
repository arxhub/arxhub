import type { Preview } from '@storybook/vue3-vite'
import ReviewLayer from '../src/review/ReviewLayer.vue'
import '../src/setup'

const preview: Preview = {
  parameters: { layout: 'fullscreen' },
  globalTypes: {
    theme: {
      description: 'Тема',
      toolbar: {
        title: 'Тема',
        icon: 'paintbrush',
        items: [
          { value: 'light', title: 'Светлая' },
          { value: 'dark', title: 'Тёмная' },
        ],
      },
    },
  },
  initialGlobals: { theme: 'light' },
  decorators: [
    (story, context) => {
      // Updating the iframe's root also themes teleports without remounting the current story.
      const dark = context.globals.theme === 'dark'
      document.documentElement.dataset.theme = dark ? 'dark' : 'light'
      document.documentElement.dataset.arxhubTheme = dark ? 'default-dark' : 'default'
      document.documentElement.lang = 'ru'
      return {
        components: { Story: story(), ReviewLayer },
        setup: () => ({ storyId: context.id }),
        template: '<Story /><ReviewLayer :key="storyId" :story-id="storyId" />',
      }
    },
  ],
}

export default preview
