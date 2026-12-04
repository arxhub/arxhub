import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ControlsExample from '../../controls/ControlsExample.vue'
import ExampleFrame from '../../ExampleFrame.vue'

const meta = {
  // Paired frame files keep their existing, disjoint story IDs for review links.
  id: 'ui-controls',
  title: 'Desktop/UIKit/Элементы управления',
  component: ControlsExample,
  parameters: { controls: { disable: true } },
} satisfies Meta<typeof ControlsExample>

export default meta
type Story = StoryObj<typeof meta>

export const DesktopLight: Story = {
  name: 'Основные',
  render: () => ({
    components: { ExampleFrame, ControlsExample },
    template: '<ExampleFrame frame="desktop"><ControlsExample /></ExampleFrame>',
  }),
}
