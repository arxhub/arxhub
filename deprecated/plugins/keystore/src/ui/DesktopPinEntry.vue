<script setup lang="ts">
import { Button, Input } from '@arxhub/uikit/core'
import type { PinEntryProps } from './pin-entry'
import { usePinEntry } from './use-pin-entry'

const props = defineProps<PinEntryProps>()
const emit = defineEmits<{ 'update:modelValue': [string]; submit: [] }>()
const { onInput, confirm, fixed, maxLength, focus } = usePinEntry(
  props,
  (value) => emit('update:modelValue', value),
  () => emit('submit'),
)
defineExpose({ focus })
</script>

<template>
  <div class="pin" :class="{ fixed }">
    <div class="field">
      <Input
        ref="input"
        type="password"
        mono
        inputmode="numeric"
        :model-value="modelValue"
        :maxlength="maxLength"
        :disabled="disabled"
        :placeholder="placeholder"
        :autocomplete="autocomplete"
        :aria-label="label"
        :invalid="invalid"
        :data-testid="testId"
        @input="onInput"
        @keydown.enter.prevent="confirm"
      />
      <Button v-if="!fixed && confirmLabel" :disabled="disabled || !modelValue" @click="confirm">{{ confirmLabel }}</Button>
    </div>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
  </div>
</template>

<style scoped>
.pin {
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: 100%;
}

.field {
  display: flex;
  gap: 8px;
}

.error {
  margin: 0;
  font-size: var(--font-size-sm);
  color: var(--danger-11);
}

.fixed .error {
  text-align: center;
}
</style>
