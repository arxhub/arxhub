<script setup lang="ts">
import { ThemeSettingsPage } from '@arxhub/plugin-theme/ui'
import { ref } from 'vue'

defineProps<{ empty?: boolean }>()
const active = ref<string | null>('default')
const themes = [
  { id: 'default', title: 'ArxHub Light', base: 'light' as const },
  { id: 'default-dark', title: 'ArxHub Dark', base: 'dark' as const },
]
</script>
<template><ThemeSettingsPage :themes="empty ? [] : themes" :active-id="active" @select="active = $event" /></template>
