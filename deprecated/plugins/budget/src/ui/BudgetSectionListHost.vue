<script setup lang="ts">
import { useArxHub } from '@arxhub/uikit/hooks'
import { provide } from 'vue'
import { BudgetExtension } from '../budget-extension'
import View from './BudgetSectionList.vue'
import { BudgetUiKey } from './budget-ui-context'

const hub = useArxHub()
provide(BudgetUiKey, { budget: hub.extensions.get(BudgetExtension), logger: hub.logger })
</script>
<template><View /></template>
