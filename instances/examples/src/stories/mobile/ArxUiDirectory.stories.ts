import type { Meta, StoryObj } from '@storybook/vue3-vite'
import { MobileLight } from './Directory.stories'

const meta = {
  id: 'mobile-arx-ui-список-и-детали',
  title: 'Mobile/Arx UI/Список и детали',
  parameters: { controls: { disable: true } },
} satisfies Meta

export default meta
type Story = StoryObj<typeof meta>

export const Directory: Story = { ...MobileLight, name: 'Список, детали и редактирование' }
