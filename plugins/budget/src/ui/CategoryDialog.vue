<script setup lang="ts">
import { Button, Field, Input, ModalSurface } from '@arxhub/uikit/core'
import { useArxHub, useShellFrame } from '@arxhub/uikit/hooks'
import { ref, useId, watch } from 'vue'
import { BudgetExtension } from '../budget-extension'
import { t } from '../i18n/messages'
import type { BudgetCategory } from '../model'
import { errorMessage } from './budget-ui'

const props = defineProps<{
  open: boolean
  previous?: BudgetCategory
}>()
const emit = defineEmits<{
  'update:open': [open: boolean]
  saved: [category: BudgetCategory]
}>()

const instanceId = useId()

const arxhub = useArxHub()
const budget = arxhub.extensions.get(BudgetExtension)
const buttonSize = useShellFrame() === 'mobile' ? 'lg' : 'md'
const name = ref('')
const error = ref<string | null>(null)
const saving = ref(false)

watch(
  () => props.open,
  (open) => {
    if (!open) return
    name.value = props.previous?.name ?? ''
    error.value = null
  },
)

async function save(): Promise<void> {
  if (saving.value) return
  error.value = null
  const normalizedName = name.value.trim()
  if (!normalizedName) {
    error.value = t('categories.nameRequired')
    return
  }

  try {
    saving.value = true
    const saved = await budget.saveCategory({ ...props.previous, name: normalizedName }, props.previous)
    emit('update:open', false)
    emit('saved', saved)
  } catch (cause) {
    arxhub.logger.error('[budget] could not save category', cause)
    error.value = errorMessage(cause)
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <ModalSurface
    :open="open"
    :title="previous ? t('categories.dialogEdit') : t('categories.dialogNew')"
    size="sm"
    @close="!saving && emit('update:open', false)"
  >
    <form :id="`budget-category-form-${instanceId}`" class="form" @submit.prevent="save">
      <Field :label="t('common.name')" :for="`budget-category-name-${instanceId}`">
        <Input :id="`budget-category-name-${instanceId}`" v-model="name" autocomplete="off" :placeholder="t('categories.namePlaceholder')" :disabled="saving" />
      </Field>
      <p v-if="error" class="form-error" role="alert">{{ error }}</p>
    </form>
    <template #footer>
      <Button :size="buttonSize" variant="secondary" :disabled="saving" @click="emit('update:open', false)">{{ t('common.cancel') }}</Button>
      <Button :size="buttonSize" type="submit" :form="`budget-category-form-${instanceId}`" :disabled="saving">
        {{ saving ? t('common.saving') : t('categories.save') }}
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

.form-error {
  margin: 0;
  padding: 8px 12px;
  border: 1px solid var(--danger-6);
  border-radius: var(--radius-sm);
  background: var(--danger-2);
  color: var(--danger-11);
  font-size: var(--font-size-sm);
  line-height: var(--line-height-normal);
}
</style>
