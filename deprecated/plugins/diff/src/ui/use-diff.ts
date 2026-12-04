import { errorReason } from '@arxhub/i18n'
import { ARXHUB_KEY } from '@arxhub/uikit/hooks'
import {
  type InjectionKey,
  inject,
  type MaybeRefOrGetter,
  type Ref,
  readonly,
  ref,
  type ShallowRef,
  shallowReadonly,
  shallowRef,
  toValue,
  watch,
} from 'vue'
import { DEFAULT_DIFF_SETTINGS, type DiffSettings } from '../diff-config'
import { DiffExtension } from '../diff-extension'
import type { DiffRequest } from '../differ'
import { t } from '../i18n/messages'
import type { DiffResult } from '../model'

export interface DiffUiContext {
  diff(request: DiffRequest): Promise<DiffResult>
  settings: Readonly<Ref<DiffSettings>>
}

export const DiffUiKey: InjectionKey<DiffUiContext> = Symbol('DiffUiContext')

function diffExtension(): DiffUiContext | null {
  const provided = inject(DiffUiKey, null)
  if (provided) return provided
  const extensions = inject(ARXHUB_KEY, null)?.extensions
  if (!extensions?.has(DiffExtension)) return null
  const extension = extensions.get(DiffExtension)
  return { diff: (request) => extension.diff(request), settings: extension.settings }
}

// Runs the registry for every new request. Answers can arrive out of order (a large workbook, then a small note),
// so only the answer to the latest request is kept.
export function useDiff(request: MaybeRefOrGetter<DiffRequest | null>): {
  result: Readonly<ShallowRef<DiffResult | null>>
  loading: Readonly<Ref<boolean>>
  error: Readonly<Ref<string>>
} {
  const extension = diffExtension()
  const result = shallowRef<DiffResult | null>(null)
  const loading = ref(false)
  const error = ref('')
  let latest = 0

  watch(
    () => toValue(request),
    async (next) => {
      const ticket = ++latest
      result.value = null
      error.value = ''
      if (next == null) {
        loading.value = false
        return
      }
      if (extension == null) {
        loading.value = false
        error.value = t('disabled')
        return
      }
      loading.value = true
      try {
        const answer = await extension.diff(next)
        if (ticket === latest) result.value = answer
      } catch (cause) {
        if (ticket === latest) error.value = errorReason(cause, t('failed'))
      } finally {
        if (ticket === latest) loading.value = false
      }
    },
    { immediate: true },
  )

  return { result: shallowReadonly(result), loading: readonly(loading), error: readonly(error) }
}

// A diff mounted without the plugin (a test harness) folds by the defaults rather than refusing to draw.
export function useDiffSettings(): Readonly<Ref<DiffSettings>> {
  return diffExtension()?.settings ?? shallowRef(DEFAULT_DIFF_SETTINGS)
}
