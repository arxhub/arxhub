<script setup lang="ts">
import { EmptyState } from '@arxhub/uikit/core'
import { onMounted } from 'vue'
import { t } from '../i18n/messages'
import SettingsChangesBar from './SettingsChangesBar.vue'
import SettingsPageHost from './SettingsPageHost.vue'
import { useSettingsUi } from './settings-ui-context'

const props = defineProps<{ initialSection?: string }>()
const { settings } = useSettingsUi()
onMounted(() => {
  if (settings.openedIds.value.length) return
  const id = props.initialSection ?? settings.activeId.value ?? settings.sections.value[0]?.id
  if (id) settings.open(id)
})
</script>
<template>
  <div class="settings-content">
    <div class="settings-pages">
      <!-- Every section that has been shown stays mounted; only the active one is displayed —
           exactly what the panel store this replaced did. A `v-if` would tear the page down on
           every switch, and a page holds more than the pending-changes registry can hand back to
           it: its scroll position, a config read still in flight, the index report a custom
           section renders. -->
      <div v-for="id in settings.openedIds.value" v-show="id === settings.activeId.value" :key="id" class="settings-page">
        <SettingsPageHost :section-id="id" />
      </div>
      <EmptyState v-if="settings.openedIds.value.length === 0" fill icon="lu:settings" :text="t('page.none')" />
    </div>
    <SettingsChangesBar />
  </div>
</template>

<style scoped>
.settings-content {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.settings-pages {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.settings-page {
  width: 100%;
  height: 100%;
  overflow: hidden;
}
</style>
