<script setup lang="ts">
import { Button, Field, Input, ModalSurface, modals } from '@arxhub/uikit/core'
import { nextTick, onMounted, ref } from 'vue'
import { t } from '../i18n/messages'
import { renameDocument } from './rename-document'
import { useDocumentsUi } from './services'

const props = defineProps<{ modalId: string; path: string }>()

const { documents, logger } = useDocumentsUi()

const draft = ref(documents.displayName(props.path).text)
const field = ref<HTMLElement | null>(null)
const open = ref(true)

function close(): void {
  open.value = false
  modals.close(props.modalId)
}

function commit(): void {
  if (draft.value.trim() === '') return
  renameDocument(documents, logger, props.path, draft.value)
  close()
}

onMounted(async () => {
  await nextTick()
  field.value?.querySelector('input')?.select()
})
</script>

<template>
  <ModalSurface :open="open" :title="t('rename.title')" size="sm" @close="close">
    <div ref="field">
      <Field :label="t('rename.name')" for="rename-document-field">
        <Input id="rename-document-field" v-model="draft" autofocus data-testid="rename-document-field" @keydown.enter.prevent="commit" />
      </Field>
    </div>
    <template #footer>
      <Button block :disabled="draft.trim() === ''" data-testid="rename-document-confirm" @click="commit">{{ t('rename.confirm') }}</Button>
    </template>
  </ModalSurface>
</template>
