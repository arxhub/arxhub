import type { Meta, StoryObj } from '@storybook/vue3-vite'
import Surface from '../../plugins/EditorsExample.vue'
import { renderPlugin } from '../../plugins/render'

const meta = { title: 'Mobile/Текстовый редактор', tags: ['plugin:codemirror'], parameters: { controls: { disable: true } } } satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Populated: Story = { name: 'Markdown', render: renderPlugin('mobile', Surface, { kind: 'codemirror', state: 'populated' }) }
export const Empty: Story = { name: 'Пустой документ', render: renderPlugin('mobile', Surface, { kind: 'codemirror', state: 'empty' }) }
export const ReadFailure: Story = { name: 'Ошибка чтения', render: renderPlugin('mobile', Surface, { kind: 'codemirror', state: 'error' }) }
