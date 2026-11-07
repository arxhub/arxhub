import type { Logger } from '@arxhub/logger'
import type { DocumentsExtension } from '@arxhub/plugin-documents'
import type { SettingsExtension } from '@arxhub/plugin-settings'
import type { InjectionKey, Ref } from 'vue'
import type { SearchExtension } from '../search-extension'
import type { SearchPreferences } from './search-preferences'
import type { OpenConsole } from './use-open-console'
import type { OpenDocument } from './use-open-document'

export interface SearchUiContext {
  search: Pick<
    SearchExtension,
    | 'search'
    | 'readOnly'
    | 'revision'
    | 'status'
    | 'failure'
    | 'error'
    | 'processed'
    | 'lastScan'
    | 'documentCount'
    | 'reindex'
    | 'settings'
    | 'applySettings'
  > & { config: Pick<SearchExtension['config'], 'read' | 'write'> }
  logger: Pick<Logger, 'error'>
  viewers: Pick<DocumentsExtension, 'iconFor'>
  changes: SettingsExtension['changes']
  preferences: Ref<SearchPreferences>
  consoleQuery: Ref<string>
  openDocument: OpenDocument
  openConsole: OpenConsole
}
export const SearchUiKey: InjectionKey<SearchUiContext> = Symbol('SearchUi')
