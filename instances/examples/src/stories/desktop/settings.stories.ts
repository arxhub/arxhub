import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import SettingsExample from '../../settings/SettingsExample.vue'

const meta = {
  id: 'plugins-settings-desktop',
  title: 'Desktop/Plugins/settings',
  tags: ['plugin:settings'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>
function render(fixture = {}) {
  return () => ({
    components: { ExampleFrame, SettingsExample },
    setup: () => ({ fixture }),
    template: '<ExampleFrame frame="desktop"><SettingsExample v-bind="fixture" /></ExampleFrame>',
  })
}
export const Populated: Story = { render: render({}) }
export const Empty: Story = { render: render({ state: 'empty' }) }
export const Failure: Story = { render: render({ state: 'error' }) }
export const Navigation: Story = { render: render({ navigation: true }) }
export const Language: Story = { render: render({ language: true }) }
