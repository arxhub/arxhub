import type { ContentTabType } from '@arxhub/plugin-shell'
import { type Component, markRaw } from 'vue'
import { BUDGET_TYPE_ID } from '../contributions'
import { t } from '../i18n/messages'
import type { BudgetUiPort } from './budget-ui-context'
import { budgetBar, budgetSummary } from './budget-view'

export function budgetType(budget: BudgetUiPort, page: Component, nav: Component, sheet: Component): ContentTabType {
  return {
    id: BUDGET_TYPE_ID,
    title: () => t('type.title'),
    icon: 'lu:wallet',
    order: 30,
    pinned: false,
    content: markRaw(page),
    nav: { component: markRaw(nav), title: () => t('screen.sections') },
    bar: () => budgetBar(budget),
    summary: () => budgetSummary(budget),
    sheet: { content: markRaw(sheet) },
  }
}
