import type { Meta, StoryObj } from '@storybook/vue3-vite'
import { DesktopLight } from './Directory.stories'

const meta = {
  id: 'desktop-arx-ui-список-и-детали',
  title: 'Desktop/Arx UI/Список и детали',
  parameters: { controls: { disable: true } },
} satisfies Meta

export default meta
type Story = StoryObj<typeof meta>

export const Directory: Story = { ...DesktopLight, name: 'Список, детали и редактирование' }
