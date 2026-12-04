<script setup lang="ts">
import { ShellExtension } from '@arxhub/plugin-shell'
import { useHotkeysExtension } from '@arxhub/plugin-shell/ui'
import { useArxHub } from '@arxhub/uikit/hooks'
import { provide, watch } from 'vue'
import { SETTINGS_TYPE_ID } from '../contributions'
import { SettingsExtension } from '../settings-extension'
import SettingsWorkspace from './SettingsWorkspace.vue'
import { SettingsUiKey } from './settings-ui-context'

const hub = useArxHub()
const settings = hub.extensions.get(SettingsExtension)
const storage = hub.extensions.get(ShellExtension).workspaceStorage
const saved = storage.navOf(SETTINGS_TYPE_ID)
const initialSection = typeof saved === 'string' && settings.sections.value.some((section) => section.id === saved) ? saved : undefined
provide(SettingsUiKey, { settings, hotkeys: useHotkeysExtension(), logError: (message, cause) => hub.logger.error(message, cause) })
watch(settings.activeId, (id) => storage.setNav(SETTINGS_TYPE_ID, id))
</script>
<template><SettingsWorkspace :initial-section="initialSection" /></template>
