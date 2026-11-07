<script setup lang="ts">
import type { BudgetCategory, BudgetPlace } from '@arxhub/plugin-budget'
import { PlaceDialog, PlaceDialogKey } from '@arxhub/plugin-budget/ui'
import { Button, PageLayout } from '@arxhub/uikit/core'
import { computed, onBeforeUnmount, provide, ref } from 'vue'
import { t } from '../i18n/messages'

const props = withDefaults(defineProps<{ editing?: boolean; noCategories?: boolean; saveDelay?: number; failFirst?: boolean }>(), {
  editing: false,
  noCategories: false,
  saveDelay: 0,
  failFirst: false,
})
const open = ref(true)
const lastSaved = ref<BudgetPlace | null>(null)
const original: BudgetPlace = { id: 'park-cafe', name: 'Кофейня у парка', categoryId: 'cafes', latitude: 54.7104, longitude: 20.4522 }
const previous = computed(() => (props.editing ? (lastSaved.value ?? original) : undefined))
const categories = ref<BudgetCategory[]>(
  props.noCategories
    ? []
    : [
        { id: 'groceries', name: 'Продукты', icon: 'shopping-basket', tone: 'green', order: 0 },
        { id: 'cafes', name: 'Кафе', icon: 'coffee', tone: 'amber', order: 1 },
      ],
)
let attempts = 0
let timer: ReturnType<typeof setTimeout> | undefined
let finish: (() => void) | undefined

provide(PlaceDialogKey, {
  categories,
  async savePlace(input, previous) {
    const attempt = ++attempts
    if (props.saveDelay)
      await new Promise<void>((resolve) => {
        finish = resolve
        timer = setTimeout(() => {
          timer = undefined
          finish = undefined
          resolve()
        }, props.saveDelay)
      })
    if (props.failFirst && attempt === 1) throw new Error(t('placeExampleSaveError'))
    return { id: previous?.id ?? crypto.randomUUID(), categoryId: null, ...input }
  },
})

onBeforeUnmount(() => {
  clearTimeout(timer)
  finish?.()
})
</script>

<template>
  <PageLayout :title="t('placeExampleTitle')" :description="t('placeExampleDescription')">
    <Button @click="open = true">{{ t('placeExampleOpen') }}</Button>
    <p v-if="lastSaved" role="status" data-testid="place-saved-result">
      {{ t('placeExampleSaved') }}: {{ lastSaved.name }} · {{ lastSaved.categoryId }} · {{ lastSaved.latitude }} · {{ lastSaved.longitude }}
    </p>
  </PageLayout>
  <PlaceDialog v-model:open="open" :previous="previous" @saved="lastSaved = $event" />
</template>
