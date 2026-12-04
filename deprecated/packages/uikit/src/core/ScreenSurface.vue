<script setup lang="ts">
import { Dialog } from '@ark-ui/vue'
import { ref, watch } from 'vue'
import { useBackStack } from '../hooks/useBackStack'
import { useKeyboardInset } from '../hooks/useKeyboardInset'
// biome-ignore lint/style/useImportType: PageLayout also renders in the template
import PageLayout from './PageLayout.vue'

const props = withDefaults(defineProps<{ open: boolean; title: string; canClose?: boolean; focusLeading?: boolean }>(), { canClose: true })
const emit = defineEmits<{ close: [] }>()
const keyboardInset = useKeyboardInset()
const page = ref<InstanceType<typeof PageLayout> | null>(null)
let opener: HTMLElement | null = null
watch(
  () => props.open,
  (open) => {
    if (open) opener = document.activeElement instanceof HTMLElement ? document.activeElement : null
  },
  { immediate: true, flush: 'sync' },
)
const finalFocus = () => (opener?.isConnected && opener.getClientRects().length ? opener : null)
const initialFocus = () =>
  page.value?.$el.querySelector(props.focusLeading ? 'header button' : 'input:not([disabled]), textarea:not([disabled])') ?? null
function close(): false | void {
  if (!props.canClose) return false
  emit('close')
}
useBackStack(
  () => props.open,
  () => {
    close()
    // The owner may still be validating or saving. Keep Back armed until it actually closes.
    return false
  },
)
</script>

<template>
  <Dialog.Root :open="open" :initial-focus-el="initialFocus" :final-focus-el="finalFocus" :close-on-interact-outside="false" :close-on-escape="canClose" @update:open="$event || close()">
    <Teleport to="body">
      <Dialog.Positioner v-if="open" class="screen-positioner" :style="{ bottom: `${keyboardInset}px` }">
        <Dialog.Content class="screen-content" :aria-label="title">
          <PageLayout ref="page" :title="title">
            <template #leading><slot name="leading" /></template>
            <slot />
            <template v-if="$slots.footer" #footer><slot name="footer" /></template>
          </PageLayout>
        </Dialog.Content>
      </Dialog.Positioner>
    </Teleport>
  </Dialog.Root>
</template>

<style scoped>
.screen-positioner { position: fixed; inset: 0; z-index: var(--z-index-modal); box-sizing: border-box; padding-top: env(safe-area-inset-top); padding-bottom: env(safe-area-inset-bottom); background: var(--gray-1); }
.screen-content { height: 100%; min-width: 0; outline: none; background: var(--gray-1); color: var(--gray-12); }
</style>
