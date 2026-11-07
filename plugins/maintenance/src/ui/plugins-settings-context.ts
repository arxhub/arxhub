import type { PluginInfo } from '@arxhub/core'
import { useArxHub } from '@arxhub/uikit/hooks'
import { type InjectionKey, inject, provide } from 'vue'
import type { BootPolicy } from '../boot-policy'
import { MaintenanceExtension } from '../maintenance-extension'
export interface PluginsSettingsContext {
  policy: BootPolicy
  plugins: readonly PluginInfo[]
  maintenance: boolean
  restart(): void
}
const PluginsSettingsKey: InjectionKey<PluginsSettingsContext> = Symbol('maintenance.settings')
export function providePluginsSettings(context: PluginsSettingsContext): void {
  provide(PluginsSettingsKey, context)
}
export function usePluginsSettings(): PluginsSettingsContext {
  const context = inject(PluginsSettingsKey, null)
  if (context) return context
  const hub = useArxHub()
  return {
    policy: hub.extensions.get(MaintenanceExtension).policy,
    plugins: hub.catalog,
    maintenance: hub.maintenance,
    restart: () => window.location.reload(),
  }
}
