<script setup lang="ts">
import { useNavHost } from '@arxhub/plugin-shell/ui'
import { IconButton, Row, Strip } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'

defineEmits<{ open: [id: string] }>()
// biome-ignore lint/correctness/useHookAtTopLevel: Vue script setup is the component setup function
const host = useNavHost()
const files = ['План недели', 'Рабочие заметки', 'Новая заметка']
</script>
<template>
  <Strip :title="t('collections')"><template v-if="host" #actions><IconButton :icon="host.icon" :aria-label="host.label" @click="host.dismiss()" /></template></Strip>
  <Row v-for="file in files" :key="file" as="button" icon="lu:file-text" :label="file" @click="$emit('open', file)" />
</template>
