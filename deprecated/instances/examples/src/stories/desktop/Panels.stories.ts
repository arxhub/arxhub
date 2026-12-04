import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import PanelsExample from '../../panels/PanelsExample.vue'

const meta = {
  id: 'plugin-panels-desktop',
  title: 'Desktop/Плагины/Панели',
  tags: ['plugin:panels'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Tabs: Story = {
  name: 'Вкладки',
  render: () => ({ components: { ExampleFrame, PanelsExample }, template: '<ExampleFrame frame="desktop"><PanelsExample /></ExampleFrame>' }),
}

export const Empty: Story = {
  name: 'Нет вкладок',
  render: () => ({
    components: { ExampleFrame, PanelsExample },
    template: '<ExampleFrame frame="desktop"><PanelsExample empty /></ExampleFrame>',
  }),
}
