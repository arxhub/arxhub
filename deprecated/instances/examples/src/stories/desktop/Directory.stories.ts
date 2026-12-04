import type { Meta, StoryObj } from '@storybook/vue3-vite'
import DirectoryDesktop from '../../directory/DirectoryDesktop.vue'
import ExampleFrame from '../../ExampleFrame.vue'

const meta = {
  id: 'layouts-directory',
  title: 'Desktop/Макеты/Список и детали',
  parameters: { controls: { disable: true } },
} satisfies Meta

export default meta
type Story = StoryObj<typeof meta>

export const DesktopLight: Story = {
  name: 'Заполненный список',
  render: () => ({
    components: { ExampleFrame, DirectoryDesktop },
    template: '<ExampleFrame frame="desktop"><DirectoryDesktop /></ExampleFrame>',
  }),
}

export const DesktopEmpty: Story = {
  name: 'Пустой список',
  render: () => ({
    components: { ExampleFrame, DirectoryDesktop },
    template: '<ExampleFrame frame="desktop"><DirectoryDesktop empty /></ExampleFrame>',
  }),
}
