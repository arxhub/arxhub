import type { InjectionKey, Ref } from 'vue'
import type { BudgetExtension } from '../budget-extension'
import type { BudgetCategory } from '../model'

export interface PlaceDialogContext {
  categories: Readonly<Ref<readonly BudgetCategory[]>>
  savePlace: BudgetExtension['savePlace']
}

export const PlaceDialogKey: InjectionKey<PlaceDialogContext> = Symbol('PlaceDialogContext')
