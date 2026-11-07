import type { Logger } from '@arxhub/logger'
import { DOCUMENTS_TYPE_ID } from '@arxhub/plugin-documents'
import { ShellExtension } from '@arxhub/plugin-shell'
import { useArxHub } from '@arxhub/uikit/hooks'
import { canOpenExternally, openExternally } from '@arxhub/vfs'
import { type InjectionKey, inject } from 'vue'
import { ExplorerExtension } from '../explorer-extension'

export interface ExplorerUiServices {
  explorer: Pick<
    ExplorerExtension,
    | 'tree'
    | 'selectedPath'
    | 'renamingPath'
    | 'root'
    | 'fileTemplates'
    | 'displayName'
    | 'iconFor'
    | 'expandedPaths'
    | 'canMoveEntry'
    | 'moveEntry'
    | 'expand'
    | 'collapse'
    | 'loadRoot'
    | 'restoreExpanded'
    | 'reveal'
    | 'renameEntry'
    | 'createFile'
    | 'createDir'
    | 'deleteEntry'
    | 'getContributedActions'
    | 'importFiles'
    | 'collapseAll'
  >
  logger: Pick<Logger, 'error'>
  open(path: string): Promise<void>
  expanded(): unknown
  saveExpanded(paths: string[]): void
  activePath(): string | null
  openExternal?: (path: string) => Promise<unknown>
}

export const ExplorerUiKey: InjectionKey<ExplorerUiServices> = Symbol('ExplorerUiServices')

export function useExplorerUi(): ExplorerUiServices {
  const provided = inject(ExplorerUiKey, null)
  if (provided) return provided
  const hub = useArxHub()
  const explorer = hub.extensions.get(ExplorerExtension)
  const shell = hub.extensions.get(ShellExtension)
  return {
    explorer,
    logger: hub.logger,
    open: async (path) => {
      await shell.workspace.openObject(DOCUMENTS_TYPE_ID, { id: path })
    },
    expanded: () => shell.workspaceStorage.navOf(DOCUMENTS_TYPE_ID),
    saveExpanded: (paths) => shell.workspaceStorage.setNav(DOCUMENTS_TYPE_ID, paths),
    activePath: () => {
      const tab = shell.attachedWorkspace?.activeTab(DOCUMENTS_TYPE_ID)
      const path = tab == null ? null : shell.attachedWorkspace?.objectOf(DOCUMENTS_TYPE_ID, tab.key)?.props.path
      return typeof path === 'string' ? path : null
    },
    ...(canOpenExternally(explorer.vfs) ? { openExternal: (path: string) => openExternally(explorer.vfs, path) } : {}),
  }
}
