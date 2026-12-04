import type { Meta, StoryObj } from '@storybook/vue3-vite'
import Surface from '../../plugins/ExplorerExample.vue'
import { renderPlugin } from '../../plugins/render'

const meta = { title: 'Desktop/Файлы', tags: ['plugin:explorer'], parameters: { controls: { disable: true } } } satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Populated: Story = { name: 'Файлы и папки', render: renderPlugin('desktop', Surface, { state: 'populated' }) }
export const Empty: Story = { name: 'Пустой список', render: renderPlugin('desktop', Surface, { state: 'empty' }) }
export const ReadFailure: Story = { name: 'Ошибка чтения', render: renderPlugin('desktop', Surface, { state: 'error' }) }
