<script setup lang="ts">
import { Icon, Row } from '@arxhub/uikit/core'
import { t } from '../i18n/messages'
import { accountBalance, type BudgetAccount, type BudgetData } from '../model'
import { money } from './budget-ui'

defineProps<{ accounts: BudgetAccount[]; data: BudgetData; selectedId?: string }>()
defineEmits<{ select: [accountId: string] }>()
</script>

<template>
  <div>
    <Row v-for="account in accounts" :key="account.id" as="button" type="button" :checked="account.id === selectedId" :aria-current="account.id === selectedId ? 'true' : undefined" :list="account.includeInBalance" :wrap="!account.includeInBalance" @click="$emit('select', account.id)">
      <Icon class="account-icon" :name="account.icon" :size="14" :style="{ color: `var(--${account.tone}-11, var(--gray-11))` }" />
      <span class="name" :class="{ single: account.includeInBalance }">{{ account.name }}<span v-if="!account.includeInBalance" class="excluded">{{ t('summary.excluded') }}</span></span>
      <span class="amount">{{ money(accountBalance(data, account.id), account.currency) }}</span>
    </Row>
  </div>
</template>

<style scoped>
.name { flex: 1; min-width: 0; overflow-wrap: anywhere; text-align: start; }
.account-icon { flex-shrink: 0; }
.single { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.excluded { display: block; color: var(--gray-11); font-size: var(--font-size-sm); }
.amount { font-variant-numeric: tabular-nums; font-size: var(--font-size-sm); text-align: end; overflow-wrap: anywhere; }
</style>
