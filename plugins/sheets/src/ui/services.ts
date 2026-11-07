import type { Logger } from '@arxhub/logger'
import { useArxHub } from '@arxhub/uikit/hooks'
import { VaultVfs, VaultWatcher, type VfsChangeSource, type VirtualFileSystem } from '@arxhub/vfs'
import { type InjectionKey, inject } from 'vue'

export interface SheetsUiServices {
  files: Pick<VirtualFileSystem, 'read' | 'write' | 'head' | 'exists'>
  logger: Pick<Logger, 'error' | 'warn'>
  changes: VfsChangeSource
}

export const SheetsUiKey: InjectionKey<SheetsUiServices> = Symbol('SheetsUiServices')

export function useSheetsUi(): SheetsUiServices {
  const provided = inject(SheetsUiKey, null)
  if (provided) return provided
  const hub = useArxHub()
  return { files: hub.services.get(VaultVfs), logger: hub.logger, changes: hub.services.get(VaultWatcher) }
}
