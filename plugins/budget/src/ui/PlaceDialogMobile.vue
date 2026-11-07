<script setup lang="ts">
import { BottomSheet, Field, IconButton, RadioGroup, Row, ScreenSurface } from '@arxhub/uikit/core'
import { computed, ref, watch } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetCategory } from '../model'

const props = defineProps<{ open: boolean; title: string; formId: string; saving: boolean; categories: readonly BudgetCategory[] }>()
const categoryId = defineModel<string | null>('categoryId', { required: true })
defineEmits<{ close: []; submit: [] }>()
const pickerOpen = ref(false)
watch(
  () => [props.open, props.saving],
  ([open, saving]) => {
    if (!open || saving) pickerOpen.value = false
  },
)
const options = computed(() => [
  { value: '', label: t('common.uncategorized') },
  ...props.categories.map((category) => ({ value: category.id, label: category.name })),
])
function chooseCategory(id: string) {
  categoryId.value = id || null
  pickerOpen.value = false
}
</script>

<template>
  <ScreenSurface :open="open" :title="title" :can-close="!saving" @close="$emit('close')">
    <template #leading><IconButton icon="lu:arrow-left" size="xl" :aria-label="t('common.back')" :disabled="saving" @click="$emit('close')" /></template>
    <form :id="formId" class="form" @submit.prevent="$emit('submit')">
      <slot name="name" />
      <Field :label="t('transaction.category')">
        <Row as="button" type="button" :label="categories.find(entry => entry.id === categoryId)?.name ?? t('common.uncategorized')" next aria-haspopup="dialog" :aria-expanded="pickerOpen" :disabled="saving" @click="pickerOpen = true" />
      </Field>
      <slot name="coordinates" />
    </form>
    <template #footer><slot name="save" :block="true" /></template>
  </ScreenSurface>
  <BottomSheet :open="pickerOpen" :title="t('transaction.category')" inset @close="pickerOpen = false">
    <RadioGroup :model-value="categoryId ?? ''" :options="options" :disabled="saving" :aria-label="t('transaction.category')" @update:model-value="chooseCategory" @select="chooseCategory" />
  </BottomSheet>
</template>

<style scoped>
.form { display: flex; flex-direction: column; gap: 16px; }
</style>
