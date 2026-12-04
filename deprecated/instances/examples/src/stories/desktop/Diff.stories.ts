import type { Meta, StoryObj } from '@storybook/vue3-vite'
import Surface from '../../plugins/DiffExample.vue'
import { renderPlugin } from '../../plugins/render'

const meta = { title: 'Desktop/Сравнение', tags: ['plugin:diff'], parameters: { controls: { disable: true } } } satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Changed: Story = { name: 'Изменения', render: renderPlugin('desktop', Surface, { state: 'changed' }) }
export const Identical: Story = { name: 'Без изменений', render: renderPlugin('desktop', Surface, { state: 'identical' }) }
