import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import ShellExample from '../../shell/ShellExample.vue'

const meta = {
  id: 'plugin-shell-mobile',
  title: 'Mobile/Плагины/Оболочка',
  tags: ['plugin:shell'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Workspace: Story = {
  name: 'Рабочее пространство',
  render: () => ({ components: { ExampleFrame, ShellExample }, template: '<ExampleFrame frame="mobile"><ShellExample /></ExampleFrame>' }),
}

export const Empty: Story = {
  name: 'Нет открытых документов',
  render: () => ({
    components: { ExampleFrame, ShellExample },
    template: '<ExampleFrame frame="mobile"><ShellExample empty /></ExampleFrame>',
  }),
}
