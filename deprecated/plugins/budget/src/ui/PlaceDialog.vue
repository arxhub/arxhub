<script setup lang="ts">
import { illegalState } from '@arxhub/errors'
import { Button, Field, Input } from '@arxhub/uikit/core'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { inject, onBeforeUnmount, ref, useId, watch } from 'vue'
import { t } from '../i18n/messages'
import type { BudgetPlace } from '../model'
import { errorMessage } from './budget-ui'
import PlaceDialogDesktop from './PlaceDialogDesktop.vue'
import PlaceDialogMobile from './PlaceDialogMobile.vue'
import { PlaceDialogKey } from './place-dialog-context'

const props = defineProps<{
  open: boolean
  previous?: BudgetPlace
}>()
const emit = defineEmits<{
  'update:open': [open: boolean]
  saved: [place: BudgetPlace]
}>()

const context = inject(PlaceDialogKey)
if (!context) throw illegalState('PlaceDialog requires a PlaceDialogKey provider')
const { categories, savePlace } = context
const frame = useShellFrame()
const Surface = frame === 'mobile' ? PlaceDialogMobile : PlaceDialogDesktop
const buttonSize = frame === 'mobile' ? 'lg' : 'md'
const instanceId = useId()
const categoryId = ref<string | null>(null)
const name = ref('')
const latitude = ref('')
const longitude = ref('')
const error = ref<string | null>(null)
const saving = ref(false)
const session = ref(0)

onBeforeUnmount(() => session.value++)

watch(
  () => [props.open, props.previous] as const,
  ([open]) => {
    session.value++
    saving.value = false
    if (!open) return
    name.value = props.previous?.name ?? ''
    categoryId.value = props.previous?.categoryId ?? null
    latitude.value = props.previous?.latitude == null ? '' : String(props.previous.latitude)
    longitude.value = props.previous?.longitude == null ? '' : String(props.previous.longitude)
    error.value = null
  },
  { immediate: true },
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
  if (saving.value || !props.open) return
  error.value = null
  const normalizedName = name.value.trim()
  if (!normalizedName) {
    error.value = t('places.nameRequired')
    return
  }
  const point = coordinates()
  if (!point) return

  const current = session.value
  try {
    saving.value = true
    const place = await savePlace({ name: normalizedName, categoryId: categoryId.value, ...point }, props.previous)
    if (current !== session.value || !props.open) return
    emit('update:open', false)
    emit('saved', place)
  } catch (cause) {
    if (current !== session.value || !props.open) return
    error.value = errorMessage(cause)
  } finally {
    if (current === session.value) saving.value = false
  }
}
</script>

<template>
  <component
    :is="Surface"
    :key="session"
    v-model:category-id="categoryId"
    :open="open"
    :title="previous ? t('places.dialogEdit') : t('places.dialogNew')"
    :form-id="`budget-place-form-${instanceId}`"
    :saving="saving"
    :categories="categories"
    @close="!saving && emit('update:open', false)"
    @submit="save"
  >
    <template #name>
      <Field :label="t('common.name')" :for="`budget-place-name-${instanceId}`">
        <Input :id="`budget-place-name-${instanceId}`" v-model="name" autocomplete="off" :placeholder="t('places.namePlaceholder')" :disabled="saving" />
      </Field>
    </template>
    <template #coordinates>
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
    </template>
    <template #cancel>
      <Button :size="buttonSize" variant="secondary" :disabled="saving" @click="emit('update:open', false)">{{ t('common.cancel') }}</Button>
    </template>
    <template #save="{ block }">
      <Button :size="buttonSize" :block="block" type="submit" :form="`budget-place-form-${instanceId}`" :disabled="saving">
        {{ saving ? t('common.saving') : t('places.save') }}
      </Button>
    </template>
  </component>
</template>

<style scoped>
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
