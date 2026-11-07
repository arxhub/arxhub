<script setup lang="ts">
import { createEventBus } from '@arxhub/events'
import { createPanelStore } from '@arxhub/plugin-panels'
import { OpenTabsList, PanelsLayout } from '@arxhub/plugin-panels/ui'
import { Button, PageLayout } from '@arxhub/uikit/core'
import { ref } from 'vue'
import ControlsExample from '../controls/ControlsExample.vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { t } from '../i18n/messages'

const props = defineProps<{ empty?: boolean }>()
const store = createPanelStore(createEventBus())
store.registerPanel({ id: 'controls', title: 'Заметка', icon: 'lu:file-text', component: ControlsExample })
if (!props.empty) {
  store.openPanel('controls', undefined, 'План недели')
  store.openPanel('controls', undefined, 'Рабочие заметки')
}
const showTabs = ref(false)
</script>
<template>
  <ExampleOverlays />
  <PageLayout :title="t('collections')">
    <template #actions><Button @click="store.openPanel('controls')">{{ t('add') }}</Button><Button @click="showTabs = !showTabs">{{ t('showInNavigation') }}</Button></template>
    <OpenTabsList v-if="showTabs" :store="store" />
    <div class="panel-stage"><PanelsLayout :store="store" /></div>
  </PageLayout>
</template>
<style scoped>
.panel-stage { height: 560px; min-height: 320px; }
</style>
