import { illegalState } from '@arxhub/errors'
import { type InjectionKey, inject } from 'vue'
import type { PublishExtension } from '../publish-extension'

export type PublishUiContext = Pick<
  PublishExtension,
  'roots' | 'history' | 'enabled' | 'serverUrl' | 'publicUrl' | 'publish' | 'unpublish' | 'rollback' | 'run'
>
export const PublishUiKey: InjectionKey<PublishUiContext> = Symbol('PublishUi')
export function usePublishUi(): PublishUiContext {
  const context = inject(PublishUiKey)
  if (!context) throw illegalState('Publication UI requires a PublishUiKey provider')
  return context
}
