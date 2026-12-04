import { type CodeBackoff, deviceCodeBackoff, type KeyStore, KeyStoreExtension, LocalStorageKeyStore } from '@arxhub/plugin-keystore'
import { SettingsExtension } from '@arxhub/plugin-settings'
import { useArxHub } from '@arxhub/uikit/hooks'
import { VaultVfs, type VirtualFileSystem } from '@arxhub/vfs'
import { type InjectionKey, inject, provide, type Ref } from 'vue'
import { KeyringExtension } from '../keyring-extension'
import { PairingExtension } from '../pairing-extension'

export interface SecuritySettingsContext {
  keystore: KeyStore
  rawKeystore: KeyStore
  deviceLockRequired: boolean
  keyrings: Pick<KeyringExtension, 'keyring' | 'owner' | 'claimOwner'>
  pairingServer: Ref<string | null>
  settings: Pick<SettingsExtension, 'sections' | 'open'> | null
  vault: VirtualFileSystem | null
  backoff: CodeBackoff
  restart(): void
  warn(message: string, error: unknown): void
}
const SecuritySettingsKey: InjectionKey<SecuritySettingsContext> = Symbol('protection.security-settings')
export function provideSecuritySettings(context: SecuritySettingsContext): void {
  provide(SecuritySettingsKey, context)
}
export function useSecuritySettings(): SecuritySettingsContext {
  const provided = inject(SecuritySettingsKey, null)
  if (provided) return provided
  const hub = useArxHub()
  const keys = hub.extensions.get(KeyStoreExtension)
  let vault: VirtualFileSystem | null = null
  try {
    vault = hub.services.get(VaultVfs)
  } catch {
    /* A composition without a vault has nothing it can clear. */
  }
  return {
    keystore: keys.keystore,
    rawKeystore: new LocalStorageKeyStore(),
    deviceLockRequired: keys.deviceLockRequired,
    keyrings: hub.extensions.get(KeyringExtension),
    pairingServer: hub.extensions.get(PairingExtension).server,
    settings: hub.extensions.has(SettingsExtension) ? hub.extensions.get(SettingsExtension) : null,
    vault,
    backoff: deviceCodeBackoff,
    restart: () => window.location.reload(),
    warn: (message, error) => hub.logger.warn(message, error),
  }
}
