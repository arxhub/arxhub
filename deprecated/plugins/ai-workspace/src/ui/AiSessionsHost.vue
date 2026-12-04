<script setup lang="ts">
import { useArxHub } from '@arxhub/uikit/hooks'
import { AiWorkspaceExtension } from '../ai-workspace-extension'
import AiSessionsSheet from './AiSessionsSheet.vue'
import { aiWorkspaceState } from './use-ai-workspace'

const state = aiWorkspaceState(useArxHub().extensions.get(AiWorkspaceExtension))
</script>
<template><AiSessionsSheet :state="state" /></template>
