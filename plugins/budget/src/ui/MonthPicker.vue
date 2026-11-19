<script setup lang="ts">
import { Button, DateRangePicker, Icon, IconButton } from '@arxhub/uikit/core'
import { computed } from 'vue'
import { t } from '../i18n/messages'
import { monthName } from '../months'
import { canMoveMonth, displayDay, localMonth, moveMonth, type DateRange } from './budget-ui'

const props = defineProps<{ month: string; range: DateRange | null }>()
const emit = defineEmits<{ month: [value: string]; range: [value: DateRange] }>()
const previous = computed(() => moveMonth((props.range?.start ?? props.month).slice(0, 7), -1))
const next = computed(() => moveMonth((props.range?.end ?? props.month).slice(0, 7), 1))
function recentMonths() {
  const current = localMonth()
  return Array.from({ length: 12 }, (_, index) => moveMonth(current, index - 11))
}
const label = computed(() => props.range
  ? `${displayDay(props.range.start, { day: 'numeric', month: 'short', year: 'numeric' })} — ${displayDay(props.range.end, { day: 'numeric', month: 'short', year: 'numeric' })}`
  : monthName(props.month))
const compactDates = computed(() => props.range
  ? [props.range.start, props.range.end].map((day) => displayDay(day, { day: '2-digit', month: '2-digit', year: 'numeric' }))
  : [])
</script>

<template>
  <div class="month-picker">
    <div class="month-control" role="group" :aria-label="t('month.label')">
    <IconButton class="month-arrow previous" icon="lu:chevron-left" size="md" :aria-label="t('month.previous')" :tooltip="t('month.previous')" tooltip-placement="bottom"
      :disabled="!canMoveMonth((range?.start ?? month).slice(0, 7), -1)" @click="emit('month', previous)" />
    <DateRangePicker :anchor="`${month}-01`" :range="range ? [range.start, range.end] : undefined" :label="t('month.choosePeriod')"
      @apply="(start, end) => emit('range', { start, end })">
      <template #trigger>
        <Button class="month-trigger" variant="ghost" icon="lu:calendar" :data-period-month="month" :aria-label="`${t('month.list')}: ${label}`" :title="label">
          <span v-if="range" class="compact-range"><span>{{ compactDates[0] }}</span><span>–</span><span>{{ compactDates[1] }}</span></span>
          <span v-else>{{ label }}</span><Icon class="month-chevron" name="lu:chevron-down" :size="14" />
        </Button>
      </template>
      <template #default="{ close }">
        <div class="month-grid" role="group" :aria-label="t('month.list')">
          <Button v-for="entry in recentMonths()" :key="entry" variant="ghost" class="month-option" :data-month="entry"
            :aria-label="monthName(entry)" :aria-pressed="!range && month === entry"
            :aria-current="entry === localMonth() ? 'date' : undefined" @click="emit('month', entry); close()">
            <span>{{ monthName(entry, false) }}</span><span class="month-year">{{ entry.slice(0, 4) }}</span>
          </Button>
        </div>
      </template>
    </DateRangePicker>
    <IconButton class="month-arrow next" icon="lu:chevron-right" size="md" :aria-label="t('month.next')" :tooltip="t('month.next')" tooltip-placement="bottom"
      :disabled="!canMoveMonth((range?.end ?? month).slice(0, 7), 1)" @click="emit('month', next)" />
    </div>
  </div>
</template>

<style scoped>
.month-picker { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; max-inline-size: 100%; }
.month-control {
  display: inline-flex;
  align-items: center;
  inline-size: 18rem;
  max-inline-size: 100%;
  border: 1px solid var(--gray-7);
  border-radius: var(--radius-sm);
  background: var(--gray-2);
}
.month-control :deep(.month-arrow) {
  align-self: stretch;
  height: auto;
  border-radius: 0;
}
.month-control :deep(.month-arrow.previous) {
  border-start-start-radius: calc(var(--radius-sm) - 1px);
  border-end-start-radius: calc(var(--radius-sm) - 1px);
}
.month-control :deep(.month-arrow.next) {
  border-start-end-radius: calc(var(--radius-sm) - 1px);
  border-end-end-radius: calc(var(--radius-sm) - 1px);
}
.month-trigger {
  flex: 1;
  min-inline-size: 0;
  height: auto;
  min-height: calc(var(--size-xs) - 2px);
  border-radius: 0;
  padding: 4px 8px;
  white-space: normal;
  overflow-wrap: anywhere;
  color: var(--gray-12);
}
.month-trigger:focus-visible { outline-offset: -2px; }
.month-trigger[aria-expanded='true'] { background: var(--gray-4); }
.month-chevron { flex-shrink: 0; color: var(--gray-11); }
.compact-range { display: flex; flex-wrap: wrap; justify-content: center; column-gap: 4px; font-variant-numeric: tabular-nums; }
.compact-range span { white-space: nowrap; }
.month-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 4px;
}
.month-option {
  flex-direction: column;
  gap: 0;
  min-height: var(--size-md);
  height: auto;
  padding: 4px;
  white-space: normal;
  overflow-wrap: anywhere;
}
.month-year { color: var(--gray-11); font-size: var(--font-size-xs); }
.month-option[aria-current] { box-shadow: inset 0 0 0 1px var(--gray-7); }
.month-option[aria-pressed='true'] { background: var(--accent-3); color: var(--accent-11); }
</style>
