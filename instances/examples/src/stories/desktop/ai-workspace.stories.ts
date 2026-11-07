import type { Meta, StoryObj } from '@storybook/vue3-vite'
import AiWorkspaceExample from '../../ai-workspace/AiWorkspaceExample.vue'
import ExampleFrame from '../../ExampleFrame.vue'

const meta = {
  id: 'plugins-ai-workspace-desktop',
  title: 'Desktop/Plugins/ai-workspace',
  tags: ['plugin:ai-workspace'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>
function render(fixture = {}) {
  return () => ({
    components: { ExampleFrame, AiWorkspaceExample },
    setup: () => ({ fixture }),
    template: '<ExampleFrame frame="desktop"><AiWorkspaceExample v-bind="fixture" /></ExampleFrame>',
  })
}
export const Populated: Story = { render: render({}) }
export const Empty: Story = { render: render({ state: 'empty' }) }
export const Failure: Story = { render: render({ state: 'error' }) }
export const Sessions: Story = { render: render({ sessionsOnly: true }) }
