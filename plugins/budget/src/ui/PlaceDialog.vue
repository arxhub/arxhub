<script setup lang="ts">
import { Button, Dropdown, Field, Input, MenuItem, ModalSurface } from '@arxhub/uikit/core'
import { useArxHub, useShellFrame } from '@arxhub/uikit/hooks'
import { ref, useId, watch } from 'vue'
import { BudgetExtension } from '../budget-extension'
import { t } from '../i18n/messages'
import type { BudgetPlace } from '../model'
import { errorMessage } from './budget-ui'

const props = defineProps<{
  open: boolean
  previous?: BudgetPlace
}>()
const emit = defineEmits<{
  'update:open': [open: boolean]
  saved: [place: BudgetPlace]
}>()

const arxhub = useArxHub()
const budget = arxhub.extensions.get(BudgetExtension)
const buttonSize = useShellFrame() === 'mobile' ? 'lg' : 'md'
const instanceId = useId()
const categoryId = ref<string | null>(null)
const name = ref('')
const latitude = ref('')
const longitude = ref('')
const error = ref<string | null>(null)
const saving = ref(false)

watch(
  () => props.open,
  (open) => {
    if (!open) return
    name.value = props.previous?.name ?? ''
    categoryId.value = props.previous?.categoryId ?? null
    latitude.value = props.previous?.latitude == null ? '' : String(props.previous.latitude)
    longitude.value = props.previous?.longitude == null ? '' : String(props.previous.longitude)
    error.value = null
  },
)

function coordinates(): Pick<BudgetPlace, 'latitude' | 'longitude'> | null {
  const latitudeText = latitude.value.trim()
  const longitudeText = longitude.value.trim()
  if (!latitudeText && !longitudeText) return { latitude: null, longitude: null }
  if (!latitudeText || !longitudeText) {
    error.value = t('places.bothCoordinates')
    return null
  }
  const parsedLatitude = Number(latitudeText.replace(',', '.'))
  const parsedLongitude = Number(longitudeText.replace(',', '.'))
  if (!Number.isFinite(parsedLatitude) || parsedLatitude < -90 || parsedLatitude > 90) {
    error.value = t('places.latitudeRange')
    return null
  }
  if (!Number.isFinite(parsedLongitude) || parsedLongitude < -180 || parsedLongitude > 180) {
    error.value = t('places.longitudeRange')
    return null
  }
  return { latitude: parsedLatitude, longitude: parsedLongitude }
}

async function save(): Promise<void> {
  error.value = null
  const normalizedName = name.value.trim()
  if (!normalizedName) {
    error.value = t('places.nameRequired')
    return
  }
  const point = coordinates()
  if (!point) return

  try {
    saving.value = true
    const place = await budget.savePlace({ name: normalizedName, categoryId: categoryId.value, ...point }, props.previous)
    emit('update:open', false)
    emit('saved', place)
  } catch (cause) {
    arxhub.logger.error('[budget] could not save place', cause)
    error.value = errorMessage(cause)
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <ModalSurface
    :open="open"
    :title="previous ? t('places.dialogEdit') : t('places.dialogNew')"
    size="sm"
    @close="!saving && emit('update:open', false)"
  >
    <form :id="`budget-place-form-${instanceId}`" class="form" @submit.prevent="save">
      <Field :label="t('common.name')" :for="`budget-place-name-${instanceId}`">
        <Input :id="`budget-place-name-${instanceId}`" v-model="name" autocomplete="off" :placeholder="t('places.namePlaceholder')" :disabled="saving" />
      </Field>
      <Field :label="t('transaction.category')">
        <Dropdown>
          <template #trigger><Button variant="secondary" :disabled="saving">{{ budget.data.value.categories.find(entry => entry.id === categoryId)?.name ?? t('common.uncategorized') }}</Button></template>
          <MenuItem value="none" @select="categoryId = null">{{ t('common.uncategorized') }}</MenuItem>
          <MenuItem v-for="entry in budget.data.value.categories" :key="entry.id" :value="entry.id" @select="categoryId = entry.id">{{ entry.name }}</MenuItem>
        </Dropdown>
      </Field>
      <div class="coordinates">
        <Field :label="t('places.latitude')" :for="`budget-place-latitude-${instanceId}`" :hint="t('common.optional')">
          <Input :id="`budget-place-latitude-${instanceId}`" v-model="latitude" inputmode="decimal" autocomplete="off" placeholder="54.7104" :disabled="saving" />
        </Field>
        <Field :label="t('places.longitude')" :for="`budget-place-longitude-${instanceId}`" :hint="t('common.optional')">
          <Input :id="`budget-place-longitude-${instanceId}`" v-model="longitude" inputmode="decimal" autocomplete="off" placeholder="20.4522" :disabled="saving" />
        </Field>
      </div>
      <p class="hint">{{ t('places.coordinatesHint') }}</p>
      <p v-if="error" class="form-error" role="alert">{{ error }}</p>
    </form>
    <template #footer>
      <Button :size="buttonSize" variant="secondary" :disabled="saving" @click="emit('update:open', false)">{{ t('common.cancel') }}</Button>
      <Button :size="buttonSize" type="submit" :form="`budget-place-form-${instanceId}`" :disabled="saving">
        {{ saving ? t('common.saving') : t('places.save') }}
      </Button>
    </template>
  </ModalSurface>
</template>

<style scoped>
.form {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.coordinates {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.hint,
.form-error {
  margin: 0;
  font-size: var(--font-size-sm);
  line-height: var(--line-height-normal);
}

.hint {
  color: var(--gray-11);
}

.form-error {
  padding: 8px 12px;
  border: 1px solid var(--danger-6);
  border-radius: var(--radius-sm);
  background: var(--danger-2);
  color: var(--danger-11);
}
</style>
