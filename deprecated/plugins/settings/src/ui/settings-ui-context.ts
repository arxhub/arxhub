import { illegalState } from '@arxhub/errors'
import type { HotkeysExtension } from '@arxhub/plugin-hotkeys'
import { type InjectionKey, inject } from 'vue'
import type { SettingsExtension } from '../settings-extension'
export interface SettingsUiContext {
  settings: Pick<SettingsExtension, 'sections' | 'activeId' | 'openedIds' | 'changes' | 'open'>
  logError: (message: string, cause: unknown) => void
  hotkeys?: HotkeysExtension
}
export const SettingsUiKey: InjectionKey<SettingsUiContext> = Symbol('SettingsUi')
export function useSettingsUi(): SettingsUiContext {
  const context = inject(SettingsUiKey)
  if (!context) throw illegalState('Settings UI requires a SettingsUiKey provider')
  return context
}
