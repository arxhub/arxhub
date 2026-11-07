import type { Meta, StoryObj } from '@storybook/vue3-vite'
import Surface from '../../plugins/EditorsExample.vue'
import { renderPlugin } from '../../plugins/render'

const meta = { title: 'Desktop/Редактор Arx', tags: ['plugin:editor'], parameters: { controls: { disable: true } } } satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Populated: Story = { name: 'Документ', render: renderPlugin('desktop', Surface, { kind: 'editor', state: 'populated' }) }
export const Empty: Story = { name: 'Пустой документ', render: renderPlugin('desktop', Surface, { kind: 'editor', state: 'empty' }) }
export const ReadFailure: Story = { name: 'Ошибка чтения', render: renderPlugin('desktop', Surface, { kind: 'editor', state: 'error' }) }
