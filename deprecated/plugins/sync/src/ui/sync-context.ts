import { SETTINGS_TYPE_ID, SettingsExtension } from '@arxhub/plugin-settings'
import { ShellExtension } from '@arxhub/plugin-shell'
import { useArxHub } from '@arxhub/uikit/hooks'
import { computed, type InjectionKey, inject, provide, type Ref } from 'vue'
import { SyncExtension } from '../sync-extension'
export interface SyncUiContext {
  sync: Pick<SyncExtension, 'status' | 'lastSynced' | 'lastConflicts' | 'lastUnresolved' | 'lastDecisions' | 'sync'>
  connected: Readonly<Ref<boolean>>
  openSettings(): void
}
const SyncUiKey: InjectionKey<SyncUiContext> = Symbol('sync.ui')
export function provideSyncUi(context: SyncUiContext): void {
  provide(SyncUiKey, context)
}
export function useSyncUi(): SyncUiContext {
  const provided = inject(SyncUiKey, null)
  if (provided) return provided
  const hub = useArxHub()
  const sync = hub.extensions.get(SyncExtension)
  return {
    sync,
    connected: computed(() => sync.engine != null),
    openSettings() {
      hub.extensions.get(SettingsExtension).open('sync')
      hub.extensions.get(ShellExtension).workspace.activateType(SETTINGS_TYPE_ID)
    },
  }
}
