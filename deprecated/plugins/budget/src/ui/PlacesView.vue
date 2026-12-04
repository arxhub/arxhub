<script setup lang="ts">
import { Button, EmptyState, IconButton, modals, Row } from '@arxhub/uikit/core'
import { toaster, useShellFrame } from '@arxhub/uikit/hooks'
import { computed, provide, ref } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetPlace } from '../model'
import { errorMessage } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import PlaceDialog from './PlaceDialog.vue'
import { PlaceDialogKey } from './place-dialog-context'

const { budget, logger } = useBudgetUi()
const touch = useShellFrame() === 'mobile'
const buttonSize = touch ? 'lg' : 'md'
const iconSize = touch ? 'xl' : 'md'
const dialogOpen = ref(false)
const editing = ref<BudgetPlace | undefined>()
const places = computed(() => budget.data.value.places)

provide(PlaceDialogKey, {
  categories: computed(() => budget.data.value.categories),
  async savePlace(input, previous) {
    try {
      return await budget.savePlace(input, previous)
    } catch (cause) {
      logger.error('[budget] could not save place', cause)
      throw cause
    }
  },
})

function create(): void {
  editing.value = undefined
  dialogOpen.value = true
}

function edit(place: BudgetPlace): void {
  editing.value = place
  dialogOpen.value = true
}

function used(place: BudgetPlace): boolean {
  return budget.data.value.transactions.some((entry) => entry.placeId === place.id)
}

function location(place: BudgetPlace): string {
  if (place.latitude === null || place.longitude === null) return t('places.noCoordinates')
  return `${place.latitude.toFixed(5)}, ${place.longitude.toFixed(5)}`
}

function confirmRemove(place: BudgetPlace): void {
  modals.openConfirmModal({
    title: t('places.removeQuestion'),
    children: t('common.removeTitle', { name: place.name }),
    labels: { confirm: t('places.remove'), cancel: t('common.cancel') },
    confirmProps: { danger: true },
    onConfirm: () => void remove(place),
  })
}

async function remove(place: BudgetPlace): Promise<void> {
  try {
    await budget.removePlace(place)
    toaster.create({ title: t('places.removed'), description: place.name, type: 'success' })
  } catch (cause) {
    logger.error('[budget] could not remove place', cause)
    toaster.create({ title: t('places.removeFailed'), description: errorMessage(cause), type: 'error' })
  }
}
defineExpose({ create })
</script>

<template>
  <section class="section" :class="{ touch }" :aria-label="touch ? t('places.title') : undefined" :aria-labelledby="touch ? undefined : 'budget-places-heading'">
    <div class="section-head">
      <div>
        <h2 v-if="!touch" id="budget-places-heading">{{ t('places.title') }}</h2>
        <p>{{ t('places.description') }}</p>
      </div>
      <Button v-if="!touch" :size="buttonSize" variant="secondary" :disabled="budget.busy.value" @click="create">{{ t('places.new') }}</Button>
    </div>

    <EmptyState v-if="places.length === 0" icon="lu:map-pin" :text="t('places.empty')">
      <template v-if="!touch" #actions><Button :size="buttonSize" @click="create">{{ t('places.createFirst') }}</Button></template>
    </EmptyState>
    <ul v-else class="list">
      <Row v-for="place in places" :key="place.id" as="li" plain wrap :data-place-id="place.id">
        <div class="row-main">
          <span class="row-title">{{ place.name }}</span>
          <span class="row-meta">{{ budget.data.value.categories.find(entry => entry.id === place.categoryId)?.name ?? t('common.uncategorized') }} · {{ location(place) }}</span>
        </div>
        <div class="row-actions">
          <IconButton
            icon="lu:pencil"
            :size="iconSize"
            :tooltip="t('places.edit')"
            :aria-label="t('places.editNamed', { name: place.name })"
            :disabled="budget.busy.value"
            @click="edit(place)"
          />
          <IconButton
            icon="lu:trash-2"
            :size="iconSize"
            :tooltip="t('places.remove')"
            :aria-label="t('places.removeNamed', { name: place.name })"
            :disabled="budget.busy.value || used(place)"
            @click="confirmRemove(place)"
          />
        </div>
      </Row>
    </ul>
    <p v-if="places.some(used)" class="footnote">{{ t('places.inUse') }}</p>
  </section>

  <PlaceDialog v-model:open="dialogOpen" :previous="editing" />
</template>

<style scoped>
.section {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.section-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

.section.touch .section-head {
  flex-direction: column;
}

h2,
.section-head p,
.footnote {
  margin: 0;
}

h2 {
  color: var(--gray-12);
  font-size: var(--font-size-lg);
  font-weight: var(--font-weight-semibold);
}

.section-head p,
.footnote,
.row-meta {
  margin-top: 4px;
  color: var(--gray-11);
  font-size: var(--font-size-sm);
  line-height: var(--line-height-normal);
}

.list {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
}

.row-main {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.row-title {
  overflow: hidden;
  color: var(--gray-12);
  font-weight: var(--font-weight-medium);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-meta {
  overflow-wrap: anywhere;
}

.row-actions {
  display: flex;
  align-items: center;
  flex-shrink: 0;
  gap: 4px;
}
</style>
