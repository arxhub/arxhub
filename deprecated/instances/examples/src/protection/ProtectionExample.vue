<script setup lang="ts">
import { keyringFromMnemonic } from '@arxhub/crypto'
import { CodeBackoff, MemoryKeyStore } from '@arxhub/plugin-keystore'
import { EntryFlow, EntryRecordStore } from '@arxhub/plugin-protection'
import {
  EntryFlowView,
  PairDeviceFlow,
  provideSecuritySettings,
  SecuritySettingsPage,
  type SecurityTaskDeps,
  type SecurityTaskKind,
  SecurityTaskView,
} from '@arxhub/plugin-protection/ui'
import { Card, ModalSurface } from '@arxhub/uikit/core'
import { ref, shallowRef } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { t } from '../i18n/messages'

const props = defineProps<{ state: 'settings' | 'entry' | 'join' | 'phrase' | 'change-code' | 'pairing' | 'pair-compare' | 'pair-expired' }>()
// The public BIP39 test vector; never a user's identity or persisted device secrets.
const phrase = 'abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about'
const store = new MemoryKeyStore()
void store.set('identity.mnemonic', phrase)
const backoff = new CodeBackoff()
const done = ref(false)
const taskOpen = ref(true)
const host = {
  phase: ref<'waiting' | 'compare' | 'expired'>(
    props.state === 'pair-compare' ? 'compare' : props.state === 'pair-expired' ? 'expired' : 'waiting',
  ),
  invitation: shallowRef({
    id: 'storybook-invitation',
    code: 'ABCD1234EFGH',
    qr: 'arxhub://pair?server=https%3A%2F%2Fexample.invalid&code=ABCD1234EFGH',
  }),
  deviceName: ref('Демонстрационный телефон'),
  ttlSeconds: ref(180),
  error: shallowRef(null),
  sas: ref('123456'),
}
const taskKind: SecurityTaskKind = props.state === 'change-code' ? 'change-code' : 'phrase'
const deps: SecurityTaskDeps = {
  locked: true,
  codeShape: 'digits-6',
  backoff,
  verify: async (code) => code === '123456',
  readPhrase: async () => phrase,
  changeCode: async () => {},
  enableLock: async () => {},
  disableLock: async () => {},
}
provideSecuritySettings({
  keystore: store,
  rawKeystore: store,
  deviceLockRequired: false,
  keyrings: { keyring: keyringFromMnemonic(phrase), owner: async () => null, claimOwner: async () => {} },
  pairingServer: ref(null),
  settings: null,
  vault: null,
  backoff,
  restart: () => {
    done.value = true
  },
  warn: (message, error) => console.warn(message, error),
})
const flow = new EntryFlow({
  records: new EntryRecordStore(null),
  store,
  locked: false,
  server: 'ask',
  inspect: async () => ({ kind: 'unreachable' }),
  onDone: () => {
    done.value = true
  },
})
if (props.state === 'join') flow.chooseJoin()
</script>
<template>
  <ExampleOverlays />
  <Card v-if="done" :title="t('saved')" />
  <SecuritySettingsPage v-else-if="state === 'settings'" />
  <EntryFlowView v-else-if="state === 'entry' || state === 'join'" :flow="flow" :inner="store" />
  <ModalSurface v-else-if="state.startsWith('pair')" :open="taskOpen" :title="t('showInNavigation')" @close="taskOpen = false"><PairDeviceFlow :host="host" server="https://example.invalid" /></ModalSurface>
  <SecurityTaskView v-else-if="taskOpen" :kind="taskKind" :deps="deps" :server="null" :keyring="null" @close="taskOpen = false" @applied="done = true" />
</template>
