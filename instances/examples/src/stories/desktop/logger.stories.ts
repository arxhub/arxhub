import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import LoggerExample from '../../logger/LoggerExample.vue'

const meta = {
  id: 'plugins-logger-desktop',
  title: 'Desktop/Plugins/logger',
  tags: ['plugin:logger'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>
function render(fixture = {}) {
  return () => ({
    components: { ExampleFrame, LoggerExample },
    setup: () => ({ fixture }),
    template: '<ExampleFrame frame="desktop"><LoggerExample v-bind="fixture" /></ExampleFrame>',
  })
}
export const Populated: Story = { render: render({}) }
export const Empty: Story = { render: render({ state: 'empty' }) }
export const Failure: Story = { render: render({ state: 'error' }) }
export const Filters: Story = { render: render({ surface: 'filters' }) }
