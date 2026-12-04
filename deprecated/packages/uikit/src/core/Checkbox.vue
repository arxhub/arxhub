<script setup lang="ts">
// biome-ignore lint/correctness/noUnusedImports: used in template
import { Checkbox } from '@ark-ui/vue'
import { useShellFrame } from '../hooks/useShellFrame'
// biome-ignore lint/correctness/noUnusedImports: used in template
import Icon from './Icon.vue'

defineProps<{
  modelValue?: boolean
  label?: string
  disabled?: boolean
  cell?: boolean
}>()

defineEmits<(e: 'update:modelValue', value: boolean) => void>()
const touch = useShellFrame() === 'mobile'
</script>

<template>
  <Checkbox.Root
    class="root"
    :class="{ touch, bare: !label, cell }"
    :checked="modelValue"
    :disabled="disabled"
    @checked-change="$emit('update:modelValue', $event.checked === true)"
  >
    <Checkbox.Control class="control">
      <Checkbox.Indicator class="indicator">
        <Icon name="lu:check" :size="touch ? 16 : 12" />
      </Checkbox.Indicator>
    </Checkbox.Control>
    <Checkbox.Label v-if="label" class="label">{{ label }}</Checkbox.Label>
    <Checkbox.HiddenInput />
  </Checkbox.Root>
</template>

<style scoped>
.root {
  display: inline-flex;
  align-items: center;
  gap: 12px;
  cursor: pointer;
  user-select: none;
}

.root.touch {
  min-width: var(--size-xl);
  min-height: var(--size-xl);
}

/* A checkbox with no label is a mark inside something else (a task in a note's text): its 48px touch target
   overlaps what surrounds it instead of pushing it 12px away on every side. */
.root.touch.bare {
  position: relative;
  min-width: 0;
  min-height: 0;
}

.root.touch.bare::before {
  content: '';
  position: absolute;
  inset: calc((var(--size-xl-half) - var(--size-xl)) / 2);
}

/* Positioned too, so the box paints above the target that surrounds it and a tap on the box lands on it. */
.root.touch.bare .control {
  position: relative;
}

.root[data-disabled] {
  cursor: not-allowed;
}

.root[data-disabled] .label {
  color: var(--gray-9);
}

.control {
  width: var(--size-xs-half);
  height: var(--size-xs-half);
  border-radius: var(--radius-xs);
  border: 1.5px solid var(--gray-7);
  background-color: var(--gray-1);
  display: flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  transition: background-color var(--duration-fast), border-color var(--duration-fast);
}

.root.touch .control {
  width: var(--size-xl-half);
  height: var(--size-xl-half);
}

/* Done is a filled box, not a tinted one — a checked row has to be readable at a glance down a list. */
.control[data-state='checked'] {
  border-color: var(--accent-9);
  background-color: var(--accent-9);
}

.control[data-disabled] {
  border-color: var(--gray-6);
  background-color: var(--gray-3);
}

.root:not(.cell) .control[data-focus-visible] {
  outline: 2px solid var(--accent-8);
  outline-offset: 1px;
}

.root.cell {
  justify-content: center;
  align-self: stretch;
  min-width: var(--size-xs);
  border-radius: var(--radius-xs);
}

.root.cell:hover:not([data-disabled]) { background: var(--gray-4); }
.root.cell[data-focus-visible] { outline: 2px solid var(--accent-8); outline-offset: -2px; }

.indicator {
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--accent-contrast);
}

.indicator[hidden] {
  display: none;
}

.label {
  font-size: var(--font-size-sm);
  color: var(--gray-12);
  font-family: var(--font-sans);
}

.root.touch .label {
  font-size: var(--font-size-md);
}
</style>
