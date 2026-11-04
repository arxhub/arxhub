<script setup lang="ts">
import { PageLayout } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import BudgetContent from './BudgetContent.vue'
import BudgetPeriod from './BudgetPeriod.vue'
import BudgetScreen from './BudgetScreen.vue'
</script>
<template>
  <BudgetScreen><PageLayout :title="t('type.title')"><BudgetPeriod :month-picker="false" /><BudgetContent /></PageLayout></BudgetScreen>
</template>
