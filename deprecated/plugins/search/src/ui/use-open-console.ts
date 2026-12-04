import { DOCUMENTS_TYPE_ID } from '@arxhub/plugin-documents'
import { PanelStoreExtension } from '@arxhub/plugin-panels'
import { ShellExtension } from '@arxhub/plugin-shell'
import { useNavHost } from '@arxhub/plugin-shell/ui'
import { useArxHub } from '@arxhub/uikit/hooks'
import { inject } from 'vue'
import { SQL_CONSOLE_PANEL } from '../contributions'
import { t } from '../i18n/messages'
import { SearchUiKey } from './search-ui-context'

export interface OpenConsole {
  open(): void
}

// Puts the SQL console in front of the owner. One console, not one per click: a second instance would hold
// a second copy of a query text that is stored per device anyway, so an open one is activated instead —
// openPanel's own dedupe does the scan-and-activate; this only names which existing instance counts.
export function useOpenConsole(): OpenConsole {
  const context = inject(SearchUiKey, null)
  if (context) return context.openConsole
  const arxhub = useArxHub()
  const { store } = arxhub.extensions.get(PanelStoreExtension)

  const shell = arxhub.extensions.get(ShellExtension)
  const navHost = useNavHost()

  function open(): void {
    shell.workspace.activateType(DOCUMENTS_TYPE_ID)
    navHost?.navigated?.()
    store.openPanel(SQL_CONSOLE_PANEL, {}, t('console.title'), undefined, () => true)
  }

  return { open }
}
