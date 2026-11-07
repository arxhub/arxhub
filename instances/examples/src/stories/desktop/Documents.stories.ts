import type { Meta, StoryObj } from '@storybook/vue3-vite'
import Surface from '../../plugins/DocumentsExample.vue'
import { renderPlugin } from '../../plugins/render'

const meta = { title: 'Desktop/Документы', tags: ['plugin:documents'], parameters: { controls: { disable: true } } } satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Name: Story = { name: 'Имя и переименование', render: renderPlugin('desktop', Surface, { state: 'name' }) }
export const Unsupported: Story = { name: 'Неизвестный формат', render: renderPlugin('desktop', Surface, { state: 'unsupported' }) }
export const Navigation: Story = { name: 'Без навигации', render: renderPlugin('desktop', Surface, { state: 'navigation' }) }
export const Rename: Story = { name: 'Переименование', render: renderPlugin('desktop', Surface, { state: 'rename' }) }
