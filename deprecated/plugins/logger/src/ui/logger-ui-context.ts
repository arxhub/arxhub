import { illegalState } from '@arxhub/errors'
import { type InjectionKey, inject } from 'vue'
import type { LogView } from '../log-view'
export const LoggerUiKey: InjectionKey<LogView> = Symbol('LoggerUi')
export function useLoggerUi(): LogView {
  const context = inject(LoggerUiKey)
  if (!context) throw illegalState('Logger UI requires a LoggerUiKey provider')
  return context
}
