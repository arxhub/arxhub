import type { Logger } from '@arxhub/logger'
import { useArxHub } from '@arxhub/uikit/hooks'
import { VaultVfs, VaultWatcher, type VfsChangeSource, type VirtualFileSystem } from '@arxhub/vfs'
import { type InjectionKey, inject } from 'vue'
import { ArxEditorExtension } from '../editor-extension'

export interface ArxEditorUiServices {
  files: Pick<VirtualFileSystem, 'read' | 'write' | 'exists'>
  logger: Pick<Logger, 'error' | 'warn'>
  changes: VfsChangeSource
  editor: Pick<ArxEditorExtension, 'kit' | 'assets' | 'links' | 'history' | 'drafts' | 'publicationActions' | 'documentIcons'>
}

export const ArxEditorUiKey: InjectionKey<ArxEditorUiServices> = Symbol('ArxEditorUiServices')

export function useArxEditorUi(): ArxEditorUiServices {
  const provided = inject(ArxEditorUiKey, null)
  if (provided) return provided
  const hub = useArxHub()
  return {
    files: hub.services.get(VaultVfs),
    logger: hub.logger,
    changes: hub.services.get(VaultWatcher),
    editor: hub.extensions.get(ArxEditorExtension),
  }
}
