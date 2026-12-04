import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import MaintenanceExample from '../../maintenance/MaintenanceExample.vue'

const meta = {
  id: 'plugin-maintenance-desktop',
  title: 'Desktop/Плагины/Восстановление',
  tags: ['plugin:maintenance'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Plugins: Story = {
  name: 'Установленные плагины',
  render: () => ({
    components: { ExampleFrame, MaintenanceExample },
    template: '<ExampleFrame frame="desktop"><MaintenanceExample state="plugins" /></ExampleFrame>',
  }),
}

export const Recovery: Story = {
  name: 'Режим восстановления',
  render: () => ({
    components: { ExampleFrame, MaintenanceExample },
    template: '<ExampleFrame frame="desktop"><MaintenanceExample state="maintenance" /></ExampleFrame>',
  }),
}

export const Boot: Story = {
  name: 'Загрузка',
  render: () => ({
    components: { ExampleFrame, MaintenanceExample },
    template: '<ExampleFrame frame="desktop"><MaintenanceExample state="boot" /></ExampleFrame>',
  }),
}

export const Crash: Story = {
  name: 'Сбой загрузки',
  render: () => ({
    components: { ExampleFrame, MaintenanceExample },
    template: '<ExampleFrame frame="desktop"><MaintenanceExample state="crash" /></ExampleFrame>',
  }),
}
