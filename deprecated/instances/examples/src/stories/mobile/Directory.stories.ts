import type { Meta, StoryObj } from '@storybook/vue3-vite'
import DirectoryMobile from '../../directory/DirectoryMobile.vue'
import ExampleFrame from '../../ExampleFrame.vue'

const meta = {
  id: 'layouts-directory',
  title: 'Mobile/Макеты/Список и детали',
  parameters: { controls: { disable: true } },
} satisfies Meta

export default meta
type Story = StoryObj<typeof meta>

export const MobileLight: Story = {
  name: 'Заполненный список',
  render: () => ({
    components: { ExampleFrame, DirectoryMobile },
    template: '<ExampleFrame frame="mobile"><DirectoryMobile /></ExampleFrame>',
  }),
}

export const MobileEmpty: Story = {
  name: 'Пустой список',
  render: () => ({
    components: { ExampleFrame, DirectoryMobile },
    template: '<ExampleFrame frame="mobile"><DirectoryMobile empty /></ExampleFrame>',
  }),
}
