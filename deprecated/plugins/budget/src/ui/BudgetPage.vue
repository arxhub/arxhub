<script setup lang="ts">
import { useShellFrame } from '@arxhub/uikit/hooks'
import DesktopBudgetPage from './DesktopBudgetPage.vue'
import MobileBudgetPage from './MobileBudgetPage.vue'

const surface = useShellFrame() === 'mobile' ? MobileBudgetPage : DesktopBudgetPage
</script>

<template><component :is="surface" /></template>
