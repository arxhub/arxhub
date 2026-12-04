import { DocumentsExtension } from '@arxhub/plugin-documents'
import { SettingsExtension } from '@arxhub/plugin-settings'
import { useArxHub } from '@arxhub/uikit/hooks'
import { inject } from 'vue'
import { SearchExtension } from '../search-extension'
import { SearchUiKey } from './search-ui-context'

// Existing application callers keep their extension adapter; isolated hosts provide the same ports.
export function useSearchServices() {
  const context = inject(SearchUiKey, null)
  if (context) return context
  const hub = useArxHub()
  return {
    search: hub.extensions.get(SearchExtension),
    logger: hub.logger,
    get viewers() {
      return hub.extensions.get(DocumentsExtension)
    },
    get changes() {
      return hub.extensions.get(SettingsExtension).changes
    },
  }
}
