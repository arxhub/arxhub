import type { Meta, StoryObj } from '@storybook/vue3-vite'
import Surface from '../../plugins/PreviewExample.vue'
import { renderPlugin } from '../../plugins/render'

const meta = { title: 'Desktop/Просмотр', tags: ['plugin:preview'], parameters: { controls: { disable: true } } } satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Image: Story = { name: 'Изображение', render: renderPlugin('desktop', Surface, { state: 'image' }) }
export const Audio: Story = { name: 'Аудио', render: renderPlugin('desktop', Surface, { state: 'audio' }) }
export const Pdf: Story = { name: 'PDF', render: renderPlugin('desktop', Surface, { state: 'pdf' }) }
export const Loading: Story = { name: 'Загрузка', render: renderPlugin('desktop', Surface, { state: 'loading' }) }
export const ReadFailure: Story = { name: 'Ошибка чтения', render: renderPlugin('desktop', Surface, { state: 'error' }) }
