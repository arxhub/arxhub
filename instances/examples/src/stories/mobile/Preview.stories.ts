import type { Meta, StoryObj } from '@storybook/vue3-vite'
import Surface from '../../plugins/PreviewExample.vue'
import { renderPlugin } from '../../plugins/render'

const meta = { title: 'Mobile/Просмотр', tags: ['plugin:preview'], parameters: { controls: { disable: true } } } satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Image: Story = { name: 'Изображение', render: renderPlugin('mobile', Surface, { state: 'image' }) }
export const Audio: Story = { name: 'Аудио', render: renderPlugin('mobile', Surface, { state: 'audio' }) }
export const Pdf: Story = { name: 'PDF', render: renderPlugin('mobile', Surface, { state: 'pdf' }) }
export const Loading: Story = { name: 'Загрузка', render: renderPlugin('mobile', Surface, { state: 'loading' }) }
export const ReadFailure: Story = { name: 'Ошибка чтения', render: renderPlugin('mobile', Surface, { state: 'error' }) }
