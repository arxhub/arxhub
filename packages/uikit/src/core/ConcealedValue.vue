<script setup lang="ts">
import { useId } from 'vue'
import { useShellFrame } from '../hooks/useShellFrame'
import { t } from '../i18n/messages'
import Button from './Button.vue'
import Icon from './Icon.vue'

defineProps<{ showLabel?: string; hideLabel?: string }>()
const hidden = defineModel<boolean>('hidden', { default: true })
const id = useId()
const touch = useShellFrame() === 'mobile'
</script>

<template>
  <Button variant="ghost" class="concealed-value" :class="{ touch }" :aria-label="hidden ? (showLabel ?? t('concealed.show')) : undefined"
    :aria-labelledby="hidden ? undefined : id + '-value ' + id + '-action'" @click="hidden = !hidden">
    <span v-if="hidden" class="glass" aria-hidden="true" />
    <span v-else :id="id + '-value'" class="revealed"><slot /></span>
    <Icon class="eye" :name="hidden ? 'lu:eye-off' : 'lu:eye'" :size="16" />
    <span v-if="!hidden" :id="id + '-action'" hidden>{{ hideLabel ?? t('concealed.hide') }}</span>
  </Button>
</template>

<style scoped>
.concealed-value {
  display: inline-grid;
  vertical-align: top;
  grid-template-columns: minmax(0, 1fr) auto;
  justify-items: start;
  align-items: start;
  align-content: center;
  inline-size: calc(7em + 16px + var(--space-2));
  max-inline-size: 100%;
  height: auto;
  min-height: var(--size-xs);
  padding: 0;
  line-height: var(--line-height-tight);
  text-align: start;
  white-space: normal;
  overflow-wrap: anywhere;
}
.concealed-value.touch { min-height: var(--size-xl); }
.eye { margin-block-start: max(0px, calc((1.25em - 16px) / 2)); }
/* The mask has its own dimensions and texture. Hidden values never enter the DOM. */
.glass {
  inline-size: 100%;
  block-size: 1.25em;
  border-radius: var(--radius-sm);
  background:
    radial-gradient(ellipse at 45% 70%, var(--gray-a5), transparent 70%),
    linear-gradient(145deg, var(--gray-a2), var(--gray-a4));
  box-shadow: inset 0 1px 0 var(--gray-a5);
}
.revealed { min-width: 0; }
@media (prefers-reduced-motion: no-preference) {
  .glass, .revealed { animation: appear var(--duration-normal) ease-out; }
}
@keyframes appear { from { opacity: 0; } }
</style>
