<script setup lang="ts">
import { useArxHub } from '@arxhub/uikit/hooks'
import { provide } from 'vue'
import { PublishExtension } from '../publish-extension'
import View from './PublishedPathsSheet.vue'
import { PublishUiKey } from './publish-ui-context'

provide(PublishUiKey, useArxHub().extensions.get(PublishExtension))
</script>
<template><View /></template>
