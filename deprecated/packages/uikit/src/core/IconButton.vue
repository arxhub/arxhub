<script setup lang="ts">
import { computed } from 'vue'
import { useShellFrame } from '../hooks/useShellFrame'
import Icon from './Icon.vue'
import type { Placement } from './placement'
import Tooltip from './Tooltip.vue'

// inheritAttrs:false so consumer class/listeners land on the <button>, not the Tooltip wrapper.
defineOptions({ inheritAttrs: false })

const props = withDefaults(
  defineProps<{
    icon?: string
    // `row` is an action inside a Row: a small box on the desktop, the whole touch row's height on the
    // phone, with the row's own icon size (DS-8) on both.
    size?: 'xs' | 'sm' | 'md' | 'lg' | 'xl' | 'row' | 'fab'
    active?: boolean
    disabled?: boolean
    tooltip?: string
    tooltipPlacement?: Placement
    ariaLabel?: string
    type?: 'button' | 'submit' | 'reset'
  }>(),
  { size: 'sm', type: 'button', tooltipPlacement: 'top' },
)

// One optical size across the set: a single-weight glyph at ~14px inside a larger hit box, so chrome
// icons read as labels rather than as buttons of their own. `lg` fills a Strip (--size-md); `xl`
// fills a touch status/dock band (--size-xl).
const touch = useShellFrame() === 'mobile'
const iconSize = computed(() => ({ xs: 12, sm: 14, md: 16, lg: 20, xl: 20, fab: 24, row: touch ? 16 : 14 })[props.size])
const sizeClass = computed(() => (props.size === 'row' ? (touch ? 'size-xl' : 'size-sm') : `size-${props.size}`))
</script>

<template>
  <Tooltip v-if="tooltip" :label="tooltip" :placement="tooltipPlacement">
    <button
      class="icon-button"
      :class="[sizeClass, { active }]"
      :type="type"
      :disabled="disabled"
      :aria-label="ariaLabel ?? tooltip"
      :aria-pressed="active || undefined"
      v-bind="$attrs"
    >
      <Icon v-if="icon" :name="icon" :size="iconSize" />
      <slot v-else />
    </button>
  </Tooltip>
  <button
    v-else
    class="icon-button"
    :class="[sizeClass, { active }]"
    :type="type"
    :disabled="disabled"
    :aria-label="ariaLabel"
    :aria-pressed="active || undefined"
    v-bind="$attrs"
  >
    <Icon v-if="icon" :name="icon" :size="iconSize" />
    <slot v-else />
  </button>
</template>

<style scoped>
.icon-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  padding: 0;
  background: transparent;
  border: none;
  border-radius: var(--radius-xs);
  color: var(--gray-11);
  font-family: var(--font-sans);
  font-size: var(--font-size-xs);
  line-height: var(--line-height-none);
  cursor: pointer;
  transition: background-color var(--duration-fast), color var(--duration-fast);
}

.icon-button:hover:not(:disabled) {
  background-color: var(--gray-4);
  color: var(--gray-12);
}

.icon-button.active {
  background-color: var(--accent-3);
  color: var(--accent-11);
}

.icon-button:disabled {
  background-color: var(--gray-3);
  color: var(--gray-9);
  cursor: not-allowed;
}

.icon-button:focus-visible {
  outline: 2px solid var(--accent-8);
  outline-offset: -1px;
}

.size-xs {
  width: var(--size-md-half);
  height: var(--size-md-half);
}

.size-sm {
  width: var(--size-xl-half);
  height: var(--size-xl-half);
}

.size-md {
  width: var(--size-2xs);
  height: var(--size-2xs);
}

.size-lg {
  width: var(--size-md);
  height: var(--size-md);
}

.size-xl {
  width: var(--size-xl);
  height: var(--size-xl);
}
.size-fab {
  width: var(--size-xl-plus);
  height: var(--size-xl-plus);
  border-radius: var(--radius-2xl);
  background: var(--accent-9);
  color: var(--accent-contrast);
  box-shadow: var(--shadow-md);
}
.size-fab:hover:not(:disabled) { background: var(--accent-10); color: var(--accent-contrast); }
</style>
