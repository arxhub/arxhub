import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import PublishExample from '../../publish/PublishExample.vue'

const meta = {
  id: 'plugins-publish-desktop',
  title: 'Desktop/Plugins/publish',
  tags: ['plugin:publish'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>
function render(fixture = {}) {
  return () => ({
    components: { ExampleFrame, PublishExample },
    setup: () => ({ fixture }),
    template: '<ExampleFrame frame="desktop"><PublishExample v-bind="fixture" /></ExampleFrame>',
  })
}
export const Populated: Story = { render: render({}) }
export const Empty: Story = { render: render({ state: 'empty' }) }
export const Disabled: Story = { render: render({ state: 'disabled' }) }
export const Failure: Story = { render: render({ state: 'error' }) }
export const Paths: Story = { render: render({ paths: true }) }
