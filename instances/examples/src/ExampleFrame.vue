<script setup lang="ts">
import { provideShellFrame, type ShellFrame } from '@arxhub/uikit/hooks'
import { onBeforeUnmount, onMounted } from 'vue'

const props = defineProps<{ frame: ShellFrame }>()
provideShellFrame(props.frame)

function keepPreviewOpen(event: Event) {
  const original = (event as CustomEvent<{ originalEvent: Event }>).detail?.originalEvent
  const target = original?.target as Node | null
  // Ark observes parent frames too; Storybook's manager is outside the example's interaction boundary.
  if (target?.ownerDocument && target.ownerDocument !== document) event.preventDefault()
}
const outsideEvents = ['pointerdown.outside', 'focus.outside']
onMounted(() => {
  for (const event of outsideEvents) document.addEventListener(event, keepPreviewOpen, true)
})
onBeforeUnmount(() => {
  for (const event of outsideEvents) document.removeEventListener(event, keepPreviewOpen, true)
})
</script>

<template>
  <div class="example-frame" :class="frame">
    <slot />
  </div>
</template>

<style scoped>
.example-frame {
  height: 100dvh;
  min-height: 320px;
  width: 100%;
  background: var(--gray-1);
  color: var(--gray-12);
  font-family: var(--font-sans);
}
.mobile {
  max-width: 412px;
  margin-inline: auto;
}
</style>
