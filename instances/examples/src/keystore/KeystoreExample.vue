<script setup lang="ts">
import { enableDeviceLock, MemoryKeyStore } from '@arxhub/plugin-keystore'
import { CreateCode, ForgotCode, UnlockGate } from '@arxhub/plugin-keystore/ui'
import { Card } from '@arxhub/uikit/core'
import { onMounted, ref } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { t } from '../i18n/messages'

const props = defineProps<{ state: 'unlock' | 'setup' | 'legacy' | 'forgot' }>()
const store = new MemoryKeyStore()
const ready = ref(props.state !== 'unlock' && props.state !== 'legacy')
const done = ref(false)
const forgotOpen = ref(true)
onMounted(async () => {
  if (ready.value) return
  await enableDeviceLock(store, '123456')
  ready.value = true
})
</script>
<template>
  <ExampleOverlays />
  <Card v-if="done" :title="t('saved')" />
  <CreateCode v-else-if="state === 'setup'" :inner="store" :on-done="() => done = true" />
  <ForgotCode v-else-if="state === 'forgot'" :open="forgotOpen" @close="forgotOpen = false" @erase="done = true; forgotOpen = false" />
  <UnlockGate v-else-if="ready" :inner="store" mode="unlock" :code-shape="state === 'legacy' ? 'legacy' : 'digits-6'" :on-done="() => done = true" :on-erased="() => done = true" />
</template>
