import type { Logger } from '@arxhub/logger'
import { useArxHub } from '@arxhub/uikit/hooks'
import { canOpenExternally, openExternally } from '@arxhub/vfs'
import { type InjectionKey, inject } from 'vue'
import { DocumentsExtension } from '../documents-extension'

export interface DocumentsUiServices {
  documents: Pick<DocumentsExtension, 'displayName' | 'renameObject' | 'registerOpenView' | 'registerViewBar' | 'freePath' | 'iconFor' | 'nav'>
  logger: Pick<Logger, 'error' | 'warn'>
  openExternal?: (path: string) => Promise<unknown>
}

export const DocumentsUiKey: InjectionKey<DocumentsUiServices> = Symbol('DocumentsUiServices')

export function useDocumentsUi(): DocumentsUiServices {
  const provided = inject(DocumentsUiKey, null)
  if (provided) return provided
  const hub = useArxHub()
  const documents = hub.extensions.get(DocumentsExtension)
  return {
    documents,
    logger: hub.logger,
    ...(canOpenExternally(documents.vfs) ? { openExternal: (path: string) => openExternally(documents.vfs, path) } : {}),
  }
}
