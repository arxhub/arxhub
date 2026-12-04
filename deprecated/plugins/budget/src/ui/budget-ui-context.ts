import { illegalState } from '@arxhub/errors'
import type { Logger } from '@arxhub/logger'
import { type InjectionKey, inject } from 'vue'
import type { BudgetExtension } from '../budget-extension'

export type BudgetUiPort = Pick<
  BudgetExtension,
  | 'data'
  | 'status'
  | 'error'
  | 'failure'
  | 'busy'
  | 'refresh'
  | 'saveAccount'
  | 'updateAccount'
  | 'removeAccount'
  | 'saveCategory'
  | 'removeCategory'
  | 'savePlace'
  | 'removePlace'
  | 'saveTransaction'
  | 'duplicateTransaction'
  | 'removeTransaction'
  | 'locate'
  | 'addReceiptPhoto'
  | 'discardReceiptPhoto'
  | 'readReceiptPhoto'
  | 'scanReceiptPhoto'
  | 'lookupReceipt'
>
export interface BudgetUiContext {
  budget: BudgetUiPort
  quickExpenseEntry?: boolean
  convertAmount?: (minor: number, from: string, to: string) => number | undefined
  estimateBalance?: (currency: string) => { amount: number; converted: boolean } | { missing: string[] } | null
  logger: Pick<Logger, 'info' | 'warn' | 'error'>
}
export const BudgetUiKey: InjectionKey<BudgetUiContext> = Symbol('BudgetUi')
export function useBudgetUi(): BudgetUiContext {
  const context = inject(BudgetUiKey)
  if (!context) throw illegalState('Budget UI requires a BudgetUiKey provider')
  return context
}
