<script setup lang="ts">
import { useArxHub } from '@arxhub/uikit/hooks'
import { provide } from 'vue'
import { SettingsExtension } from '../settings-extension'
import View from './SettingsSectionList.vue'
import { SettingsUiKey } from './settings-ui-context'

const hub = useArxHub()
provide(SettingsUiKey, { settings: hub.extensions.get(SettingsExtension), logError: (message, cause) => hub.logger.error(message, cause) })
</script>
<template><View v-bind="$attrs" /></template>
