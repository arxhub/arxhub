import type { Logger } from '@arxhub/logger'
import { useArxHub } from '@arxhub/uikit/hooks'
import { VaultVfs, VaultWatcher, type VfsChangeSource, type VirtualFileSystem } from '@arxhub/vfs'
import { type InjectionKey, inject } from 'vue'

export interface CodeMirrorUiServices {
  files: Pick<VirtualFileSystem, 'read' | 'write'>
  logger: Pick<Logger, 'error' | 'warn'>
}

export const CodeMirrorUiKey: InjectionKey<CodeMirrorUiServices> = Symbol('CodeMirrorUiServices')

export function useCodeMirrorUi(): CodeMirrorUiServices {
  const provided = inject(CodeMirrorUiKey, null)
  if (provided) return provided
  const hub = useArxHub()
  return { files: hub.services.get(VaultVfs), logger: hub.logger }
}
