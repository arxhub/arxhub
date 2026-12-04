<script setup lang="ts">
import { useLanguage } from '@arxhub/i18n'
import LanguageSettingsPage from './LanguageSettingsPage.vue'

const { preference, setPreference } = useLanguage()
</script>
<template><LanguageSettingsPage :preference="preference" :set-preference="setPreference" /></template>
