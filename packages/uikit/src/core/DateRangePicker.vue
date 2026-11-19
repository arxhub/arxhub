<script setup lang="ts">
import { DatePicker, type DateValue, parseDate } from '@ark-ui/vue/date-picker'
import { Popover } from '@ark-ui/vue/popover'
import { locale } from '@arxhub/i18n'
import { computed, nextTick, ref, useId, useTemplateRef } from 'vue'
import { t } from '../i18n/messages'
import Button from './Button.vue'
import Field from './Field.vue'
import IconButton from './IconButton.vue'
import Input from './Input.vue'
import ScrollArea from './ScrollArea.vue'

const props = defineProps<{ anchor: string; range?: [string, string]; label: string }>()
const emit = defineEmits<{ apply: [start: string, end: string] }>()
const open = ref(false)
const calendar = ref(false)
const start = ref('')
const end = ref('')
const startField = useTemplateRef('startField')
const calendarId = useId()
const positioning = { placement: 'bottom-start', strategy: 'fixed', gutter: 8 } as const

function readDate(text: string): DateValue | undefined {
  const match = /^(\d{2})\.(\d{2})\.(?!0000)(\d{4})$/.exec(text)
  if (!match) return
  const [, day, month, year] = match
  const iso = `${year}-${month}-${day}`
  try {
    const date = parseDate(iso)
    if (date.toString() === iso) return date
  } catch {
    return
  }
}

const startDate = computed(() => readDate(start.value))
const endDate = computed(() => readDate(end.value))
const backwards = computed(() => startDate.value && endDate.value && endDate.value.compare(startDate.value) < 0)
const dates = computed(() => {
  if (!startDate.value) return []
  return endDate.value && !backwards.value ? [startDate.value, endDate.value] : [startDate.value]
})
const invalidStart = computed(() => start.value.length === 10 && !startDate.value)
const invalidEnd = computed(() => (end.value.length === 10 && !endDate.value) || !!backwards.value)

function displayDate(iso?: string): string {
  return iso?.split('-').reverse().join('.') ?? ''
}

function setDates(value: DateValue[]) {
  start.value = displayDate(value[0]?.toString())
  end.value = displayDate(value[1]?.toString())
}

function editDate(value: string | undefined, field: 'start' | 'end', focusDay: (date: DateValue) => void) {
  const draft = field === 'start' ? start : end
  draft.value = value ?? ''
  const date = readDate(draft.value)
  if (date) focusDay(date)
}

function changeOpen(value: boolean) {
  open.value = value
  if (!value) calendar.value = false
}

async function showCalendar() {
  start.value = displayDate(props.range?.[0])
  end.value = displayDate(props.range?.[1])
  calendar.value = true
  await nextTick()
  startField.value?.focus()
}

function apply() {
  if (dates.value.length !== 2) return
  const [startDay, endDay] = dates.value
  emit('apply', startDay.toString(), endDay.toString())
  changeOpen(false)
}
</script>

<template>
  <Popover.Root :open="open" :positioning="positioning" lazy-mount unmount-on-exit @update:open="changeOpen">
    <Popover.Trigger as-child><slot name="trigger" /></Popover.Trigger>
    <Teleport to="body">
      <Popover.Positioner class="range-positioner">
        <Popover.Content class="range-popover" :aria-label="label">
          <ScrollArea class="range-scroll">
            <div class="picker-panel">
              <slot v-if="!calendar" :close="() => changeOpen(false)" />
              <DatePicker.Root v-else inline selection-mode="range" :close-on-select="false"
                :locale="locale()" :default-focused-value="parseDate(range?.[0] ?? anchor)"
                :model-value="dates" @update:model-value="setDates">
                <DatePicker.Context v-slot="picker">
                  <div class="range-fields">
                    <Field :label="`${t('dateRange.from')} *`" :for="`${calendarId}-from`">
                      <Input :id="`${calendarId}-from`" ref="startField" :model-value="start" maxlength="10" aria-required="true"
                        :invalid="invalidStart" :placeholder="t('dateRange.format')" :aria-label="t('dateRange.from')"
                        @update:model-value="editDate($event, 'start', picker.setFocusedValue)" @keydown.enter.prevent="apply" />
                    </Field>
                    <Field :label="`${t('dateRange.to')} *`" :for="`${calendarId}-to`">
                      <Input :id="`${calendarId}-to`" :model-value="end" maxlength="10" aria-required="true"
                        :invalid="invalidEnd" :placeholder="t('dateRange.format')" :aria-label="t('dateRange.to')"
                        @update:model-value="editDate($event, 'end', picker.setFocusedValue)" @keydown.enter.prevent="apply" />
                    </Field>
                    <p v-if="invalidStart || invalidEnd" class="range-error" role="alert">
                      {{ backwards ? t('dateRange.order') : t('dateRange.invalid') }}
                    </p>
                  </div>
                  <DatePicker.View view="day">
                    <DatePicker.ViewControl class="calendar-nav">
                      <DatePicker.PrevTrigger as-child><IconButton icon="lu:chevron-left" size="md" :aria-label="t('dateRange.previous')" /></DatePicker.PrevTrigger>
                      <span class="calendar-title" aria-live="polite">{{ picker.visibleRangeText.start }}</span>
                      <DatePicker.NextTrigger as-child><IconButton icon="lu:chevron-right" size="md" :aria-label="t('dateRange.next')" /></DatePicker.NextTrigger>
                    </DatePicker.ViewControl>
                    <DatePicker.Table :aria-label="picker.visibleRangeText.start">
                      <DatePicker.TableHead>
                        <DatePicker.TableRow>
                          <DatePicker.TableHeader v-for="day in picker.weekDays" :key="day.long" :abbr="day.long">{{ day.short }}</DatePicker.TableHeader>
                        </DatePicker.TableRow>
                      </DatePicker.TableHead>
                      <DatePicker.TableBody>
                        <DatePicker.TableRow v-for="(week, index) in picker.weeks" :key="index">
                          <DatePicker.TableCell v-for="day in week" :key="day.toString()" :value="day">
                            <DatePicker.TableCellTrigger v-if="day.month === picker.visibleRange.start.month" class="calendar-day">
                              {{ day.day }}
                            </DatePicker.TableCellTrigger>
                          </DatePicker.TableCell>
                        </DatePicker.TableRow>
                      </DatePicker.TableBody>
                    </DatePicker.Table>
                  </DatePicker.View>
                </DatePicker.Context>
              </DatePicker.Root>
              <div class="picker-footer">
                <template v-if="calendar">
                  <Button variant="ghost" @click="changeOpen(false)">{{ t('cancel') }}</Button>
                  <Button :disabled="dates.length !== 2" @click="apply">{{ t('dateRange.apply') }}</Button>
                </template>
                <Button v-else class="choose-range" variant="ghost" icon="lu:calendar-range" block @click="showCalendar">{{ label }}</Button>
              </div>
            </div>
          </ScrollArea>
        </Popover.Content>
      </Popover.Positioner>
    </Teleport>
  </Popover.Root>
</template>

<style scoped>
.range-positioner { z-index: var(--z-index-dropdown); }
.range-popover {
  display: flex;
  max-block-size: var(--available-height, 70vh);
  inline-size: 22rem;
  max-inline-size: min(var(--available-width, 100vw), calc(100vw - 32px));
  background: var(--gray-2);
  color: var(--gray-12);
  border: 1px solid var(--gray-6);
  border-radius: var(--radius-sm);
  box-shadow: var(--shadow-md);
}
.range-popover[hidden] { display: none; }
.range-scroll { flex: 1; min-inline-size: 0; }
.picker-panel { display: grid; gap: var(--space-2); padding: var(--space-2); }
.picker-footer {
  display: flex;
  justify-content: end;
  gap: 8px;
  border-block-start: 1px solid var(--gray-6);
  padding-block-start: var(--space-2);
}
.choose-range { justify-content: start; }
.range-fields { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; padding-bottom: 4px; }
.range-error { grid-column: 1 / -1; margin: 0; color: var(--danger-11); font-size: var(--font-size-sm); }
.calendar-title { font-size: var(--font-size-sm); font-weight: var(--font-weight-semibold); text-align: center; }
.calendar-nav { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
.picker-panel table { width: 100%; table-layout: fixed; border-spacing: 0; }
.picker-panel th { color: var(--gray-11); font-size: var(--font-size-xs); font-weight: var(--font-weight-medium); }
.picker-panel td { padding: 0; height: var(--size-xs); }
.calendar-day {
  display: grid;
  place-items: center;
  min-height: var(--size-xs);
  font-size: var(--font-size-sm);
  cursor: pointer;
}
.calendar-day:hover, .calendar-day[data-in-hover-range] { background: var(--gray-4); }
.calendar-day[data-in-range] { background: var(--accent-3); color: var(--accent-11); }
.calendar-day[data-selected] { background: var(--accent-9); color: var(--accent-contrast); border-radius: var(--radius-xs); }
.calendar-day:focus-visible { outline: 2px solid var(--accent-8); outline-offset: -2px; }
</style>
