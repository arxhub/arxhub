<script setup lang="ts">
import Button from './Button.vue'
import Icon from './Icon.vue'

defineProps<{
  keys: readonly { value: string; label: string; icon?: string }[]
  flat?: boolean
  disabled?: boolean
}>()
defineEmits<{ press: [value: string] }>()
</script>

<template>
  <div class="numeric-keypad" :class="{ flat }">
    <Button v-for="key in keys" :key="key.value" class="key" :variant="flat ? 'ghost' : 'secondary'" :disabled="disabled" :aria-label="key.label" @click="$emit('press', key.value)">
      <Icon v-if="key.icon" :name="key.icon" :size="20" />
      <template v-else>{{ key.label }}</template>
    </Button>
  </div>
</template>

<style scoped>
.numeric-keypad {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}
.key {
  height: var(--size-2xl);
  font-size: var(--font-size-xl);
  font-variant-numeric: tabular-nums;
}
.flat { gap: 0; background: var(--gray-2); }
.flat .key { height: var(--size-xl); }
</style>
