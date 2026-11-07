<script setup lang="ts">
import { Button, Dropdown, Field, MenuItem, ModalSurface } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import type { BudgetCategory } from '../model'

defineProps<{ open: boolean; title: string; formId: string; saving: boolean; categories: readonly BudgetCategory[] }>()
const categoryId = defineModel<string | null>('categoryId', { required: true })
defineEmits<{ close: []; submit: [] }>()
</script>

<template>
  <ModalSurface :open="open" :title="title" size="sm" @close="$emit('close')">
    <form :id="formId" class="form" @submit.prevent="$emit('submit')">
      <slot name="name" />
      <Field :label="t('transaction.category')">
        <Dropdown>
          <template #trigger><Button variant="secondary" :disabled="saving">{{ categories.find(entry => entry.id === categoryId)?.name ?? t('common.uncategorized') }}</Button></template>
          <MenuItem value="none" @select="categoryId = null">{{ t('common.uncategorized') }}</MenuItem>
          <MenuItem v-for="entry in categories" :key="entry.id" :value="entry.id" @select="categoryId = entry.id">{{ entry.name }}</MenuItem>
        </Dropdown>
      </Field>
      <slot name="coordinates" />
    </form>
    <template #footer><slot name="cancel" /><slot name="save" :block="false" /></template>
  </ModalSurface>
</template>

<style scoped>
.form { display: flex; flex-direction: column; gap: 16px; }
</style>
