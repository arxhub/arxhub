<script setup lang="ts">
import { useArxHub } from '@arxhub/uikit/hooks'
import { provide } from 'vue'
import { logView } from '../log-view'
import { LoggerExtension } from '../logger-extension'
import View from './LogFilterField.vue'
import { LoggerUiKey } from './logger-ui-context'

const hub = useArxHub()
provide(LoggerUiKey, logView(hub.extensions.get(LoggerExtension), hub.logger))
</script>
<template><View /></template>
