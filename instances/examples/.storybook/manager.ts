import { createElement } from 'react'
import { addons, types } from 'storybook/manager-api'
import { REVIEW_PANEL_ID } from '../review/events'
import { ReviewPanel } from '../review/ManagerPanel'
import { ru } from '../src/i18n/ru'

addons.register('arxhub/review', () => {
  addons.add(REVIEW_PANEL_ID, {
    type: types.PANEL,
    title: ru.reviewComments,
    render: ({ active }) => createElement(ReviewPanel, { active: !!active }),
  })
})
