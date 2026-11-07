import type { Logger } from '@arxhub/logger'
import { VfsExtension } from '@arxhub/plugin-vfs'
import { useArxHub } from '@arxhub/uikit/hooks'
import { canOpenExternally, openExternally, type RangeReader, VaultVfs } from '@arxhub/vfs'
import { type InjectionKey, inject } from 'vue'
import { type MediaSource, resolveMediaSource } from '../media'

export interface PreviewUiServices {
  source(path: string, mime: string): Promise<MediaSource>
  openRangeReader(path: string): Promise<RangeReader>
  logger: Pick<Logger, 'error'>
  openExternal?: (path: string) => Promise<unknown>
}

export const PreviewUiKey: InjectionKey<PreviewUiServices> = Symbol('PreviewUiServices')

export function usePreviewUi(): PreviewUiServices {
  const provided = inject(PreviewUiKey, null)
  if (provided) return provided
  const hub = useArxHub()
  const vfs = hub.services.get(VaultVfs)
  return {
    source: (path, mime) => resolveMediaSource(vfs, path, mime),
    openRangeReader: (path) => hub.extensions.get(VfsExtension).openRangeReader(path),
    logger: hub.logger,
    ...(canOpenExternally(vfs) ? { openExternal: (path: string) => openExternally(vfs, path) } : {}),
  }
}
