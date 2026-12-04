<script setup lang="ts">
import { DocumentName, DocumentsNav, DocumentUnsupported, RenameDocumentDialog } from '@arxhub/plugin-documents/ui'
import { Button, PageLayout, Strip } from '@arxhub/uikit/core'
import { ref } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { t } from '../i18n/messages'
import { provideLocalDocuments } from './local-documents'

const props = defineProps<{ state: 'name' | 'unsupported' | 'navigation' | 'rename' }>()
const path = ref('Документы/План на неделю.arx')
provideLocalDocuments(path)
const renameKey = ref(0)
</script>

<template>
  <DocumentUnsupported v-if="state === 'unsupported'" path="Материалы/Архив неизвестного формата.xyz" />
  <DocumentsNav v-else-if="state === 'navigation'" />
  <PageLayout v-else :title="t('pluginDocuments')">
    <Strip><DocumentName :path="path" /></Strip>
    <p>{{ path }}</p>
    <Button v-if="state === 'rename'" @click="renameKey++">{{ t('pluginRenameDocument') }}</Button>
    <RenameDocumentDialog v-if="state === 'rename'" :key="renameKey" modal-id="fixture-rename" :path="path" />
  </PageLayout>
  <ExampleOverlays />
</template>
