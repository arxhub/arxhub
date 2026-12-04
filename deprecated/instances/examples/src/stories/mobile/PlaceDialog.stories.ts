import type { Meta, StoryObj } from '@storybook/vue3-vite'
import { renderPlaceDialog } from '../../budget/place-dialog-story'

const meta = {
  id: 'budget-place-dialog',
  title: 'Mobile/Бюджет/Форма места',
  parameters: { controls: { disable: true } },
} satisfies Meta

export default meta
type Story = StoryObj<typeof meta>

export const MobileLightNew: Story = { name: 'Новое место', render: renderPlaceDialog('mobile') }
export const MobileLightEdit: Story = { name: 'Изменение', render: renderPlaceDialog('mobile', { editing: true }) }
export const MobileLightNoCategories: Story = { name: 'Без категорий', render: renderPlaceDialog('mobile', { noCategories: true }) }
export const MobileSaving: Story = { name: 'Сохранение', render: renderPlaceDialog('mobile', { editing: true, saveDelay: 1500 }) }
export const MobileSaveError: Story = { name: 'Ошибка и повтор', render: renderPlaceDialog('mobile', { editing: true, failFirst: true }) }
