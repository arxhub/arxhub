<script setup lang="ts">
import { Button, Field, IconButton, Input } from '@arxhub/uikit/core'
import { nextTick, ref, useId, useTemplateRef } from 'vue'
import { t } from '../i18n/messages'
import type { Collection } from './model'

const props = withDefaults(defineProps<{ entry: Collection; editAction?: boolean; formId?: string }>(), { editAction: true })
const emit = defineEmits<{ save: [entry: Collection]; close: [] }>()
const editing = ref(false)
const name = ref('')
const description = ref('')
const error = ref<string | null>(null)
const fieldId = useId()
const nameInput = useTemplateRef('nameInput')
const editButton = useTemplateRef('editButton')

async function edit() {
  name.value = props.entry.name
  description.value = props.entry.description
  error.value = null
  editing.value = true
  await nextTick()
  nameInput.value?.focus()
}
async function close() {
  editing.value = false
  await nextTick()
  editButton.value?.$el.focus()
  emit('close')
}
function save() {
  if (!name.value.trim()) {
    error.value = t('enterCollectionName')
    nameInput.value?.focus()
    return
  }
  emit('save', { ...props.entry, name: name.value, description: description.value })
  void close()
}

defineExpose({ edit, close, editing })
</script>

<template>
  <form v-if="editing" :id="formId" class="details" :aria-label="t('editingCollection')" @submit.prevent="save" @keydown.esc.prevent="close">
    <h2 v-if="!formId">{{ t('editing') }}</h2>
    <Field :label="`${t('name')} *`" :for="fieldId" :error="error">
      <Input :id="fieldId" ref="nameInput" v-model="name" :aria-label="t('name')" aria-required="true" :invalid="!!error" :aria-describedby="error ? `${fieldId}-error` : undefined" />
    </Field>
    <span v-if="error" :id="`${fieldId}-error`" class="sr-only">{{ error }}</span>
    <Field :label="t('description')" :for="`${fieldId}-description`">
      <Input :id="`${fieldId}-description`" v-model="description" />
    </Field>
    <div v-if="!formId" class="actions"><Button type="submit">{{ t('save') }}</Button><Button variant="secondary" @click="close">{{ t('cancel') }}</Button></div>
  </form>
  <section v-else class="details" :aria-label="t('details')">
    <div class="detail-heading">
      <h2>{{ entry.name }}</h2>
      <IconButton v-if="editAction" ref="editButton" icon="lu:pencil" size="lg" :aria-label="t('edit')" :title="t('edit')" @click="edit" />
    </div>
    <p>{{ entry.description || t('noDescription') }}</p>
  </section>
</template>

<style scoped>
.details { display: grid; align-content: start; gap: 24px; min-width: 0; }
.detail-heading { display: flex; align-items: center; justify-content: space-between; gap: 16px; min-width: 0; }
h2 { font-size: var(--font-size-lg); font-weight: var(--font-weight-semibold); overflow-wrap: anywhere; }
p { color: var(--gray-11); overflow-wrap: anywhere; }
.actions { display: flex; flex-wrap: wrap; gap: 8px; }
.sr-only { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
</style>
