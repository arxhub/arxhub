import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import ThemeExample from '../../theme/ThemeExample.vue'

const meta = {
  id: 'plugins-theme-desktop',
  title: 'Desktop/Plugins/theme',
  tags: ['plugin:theme'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>
function render(fixture = {}) {
  return () => ({
    components: { ExampleFrame, ThemeExample },
    setup: () => ({ fixture }),
    template: '<ExampleFrame frame="desktop"><ThemeExample v-bind="fixture" /></ExampleFrame>',
  })
}
export const Populated: Story = { render: render({}) }
export const Empty: Story = { render: render({ empty: true }) }
