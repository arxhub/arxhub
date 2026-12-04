import type { Meta, StoryObj } from '@storybook/vue3-vite'
import { renderPlaceDialog } from '../../budget/place-dialog-story'

const meta = {
  id: 'budget-place-dialog',
  title: 'Desktop/Бюджет/Форма места',
  parameters: { controls: { disable: true } },
} satisfies Meta

export default meta
type Story = StoryObj<typeof meta>

export const DesktopLightNew: Story = { name: 'Новое место', render: renderPlaceDialog('desktop') }
export const DesktopLightEdit: Story = { name: 'Изменение', render: renderPlaceDialog('desktop', { editing: true }) }
export const DesktopLightNoCategories: Story = { name: 'Без категорий', render: renderPlaceDialog('desktop', { noCategories: true }) }
export const DesktopSaving: Story = { name: 'Сохранение', render: renderPlaceDialog('desktop', { editing: true, saveDelay: 1500 }) }
export const DesktopSaveError: Story = { name: 'Ошибка и повтор', render: renderPlaceDialog('desktop', { editing: true, failFirst: true }) }
