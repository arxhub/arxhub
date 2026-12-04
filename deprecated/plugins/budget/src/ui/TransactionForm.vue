<script setup lang="ts">
import { Button, Field, Icon, IconButton, Input, modals, Row, Segmented } from '@arxhub/uikit/core'
import { useBackStack } from '@arxhub/uikit/hooks'
import { type ComponentPublicInstance, computed, nextTick, onBeforeUnmount, ref, useSlots, watch } from 'vue'
import { calculate } from '../calculator'
import { t } from '../i18n/messages'
import type { BudgetAttachment, BudgetPlace, BudgetTransaction, FiscalReceipt, TransactionKind } from '../model'
import { parseAmount } from '../money'
import { nearestKnownPlace } from '../places'
import AccountDialog from './AccountDialog.vue'
import { appendAmountKey, stepAfterAmount, stepAfterPlace } from './amount-controller'
import { accountCurrency, amountInput, errorMessage, localDate, money } from './budget-ui'
import { useBudgetUi } from './budget-ui-context'
import CategoryDialog from './CategoryDialog.vue'
import { createEditSession } from './edit-controller'
import PurchaseItemsEditor from './PurchaseItemsEditor.vue'
import { itemsSubtotal, type PurchaseItemDraft, purchaseItemDraft, purchaseItems } from './purchase-draft'
import ReceiptPhotosEditor from './ReceiptPhotosEditor.vue'
import TransactionChoice from './TransactionChoice.vue'

const props = defineProps<{
  open: boolean
  mobileCreate?: boolean
  previous?: BudgetTransaction
  initialKind?: TransactionKind
  initialAccountId?: string
}>()
const emit = defineEmits<{ 'update:open': [open: boolean]; saved: [] }>()

const { budget, logger, quickExpenseEntry } = useBudgetUi()
const slots = useSlots()
const step = ref<'place' | 'amount' | 'category' | 'details'>('amount')
const categoryFromAmount = ref(false)
const title = ref('')
const time = ref('')
const toAccountId = ref('')
const accountOpen = ref(false)
const categoryOpen = ref(false)
const calculator = ref(false)
const expression = ref('')
const calculatorResult = ref<number | null>(null)
const kind = ref<TransactionKind>('expense')
const accountId = ref('')
const categoryId = ref('')
const placeId = ref('')
const categoryPlace = ref<BudgetPlace>()
const placeCategoryReturn = ref<'amount' | 'details'>('amount')
const categoryChosenBeforeAmount = ref(false)
const suggestedPlaceId = ref('')
const amount = ref('')
const confirmedAmount = ref('')
let replaceAmount = false
const date = ref(localDate())
const note = ref('')
const itemDrafts = ref<PurchaseItemDraft[]>([])
const existingAttachments = ref<BudgetAttachment[]>([])
const removedAttachments = ref<BudgetAttachment[]>([])
const photoFiles = ref<File[]>([])
const fiscalReceipt = ref<FiscalReceipt | null>(null)
const error = ref<string | null>(null)
const saving = ref(false)
const amountElement = ref<ComponentPublicInstance | null>(null)
const locationState = ref<'idle' | 'locating' | 'matched' | 'selected' | 'choose' | 'unavailable'>('idle')
const currentLocation = ref<{ latitude: number; longitude: number; accuracy: number } | null>(null)
const addingPlace = ref(false)
const newPlaceName = ref('')
const savingPlace = ref(false)
const detailsOpen = ref(false)
const savedSnapshot = ref('')
let autosaveTimer: ReturnType<typeof setTimeout> | undefined
let editSession: ReturnType<typeof createEditSession<BudgetTransaction, Omit<BudgetTransaction, 'id'>>> | undefined
const uploaded = new Map<File, BudgetAttachment>()
let locationController: AbortController | null = null
let locationRun = 0
let resetting = false
let rememberedAccountId = ''

const kindOptions = computed(() => [
  { value: 'expense', label: t('common.expense') },
  { value: 'income', label: t('common.income') },
  { value: 'transfer', label: t('common.transfer') },
])
const accounts = computed(() => budget.data.value.accounts)
const categories = computed(() => budget.data.value.categories)
const places = computed(() => budget.data.value.places)
const account = computed(() => accounts.value.find((entry) => entry.id === accountId.value))
const category = computed(() => categories.value.find((entry) => entry.id === categoryId.value))
const suggestedPlace = computed(() => places.value.find((entry) => entry.id === suggestedPlaceId.value))
const nearbyPlace = computed(() => (props.mobileCreate && locationState.value === 'matched' ? suggestedPlace.value : undefined))
const placeRows = computed(() => {
  const first = nearbyPlace.value
  return first ? [first, ...places.value.filter((entry) => entry.id !== first.id)] : places.value
})
const place = computed(() => places.value.find((entry) => entry.id === placeId.value))
const quickExpense = computed(() => !!quickExpenseEntry && props.mobileCreate && kind.value === 'expense')
const currency = computed(() => account.value?.currency ?? 'RUB')
const pending = computed(() => saving.value || savingPlace.value)
const canBack = computed(
  () =>
    calculator.value ||
    (props.previous ? step.value !== 'details' : step.value !== 'place' && (step.value !== 'amount' || kind.value === 'expense')),
)
const recipients = computed(() => accounts.value.filter((entry) => entry.id !== accountId.value && entry.currency === currency.value))
const accountOptions = computed(() => accounts.value.map((a) => ({ id: a.id, name: `${a.name} · ${a.currency}` })))
const placeOptions = computed(() => [{ id: '', name: t('transaction.noPlace') }, ...places.value])
const subtotal = computed(() => itemsSubtotal(itemDrafts.value, currency.value))
const enteredAmount = computed(() => {
  try {
    const value = parseAmount(amount.value, currency.value)
    return value > 0 ? value : null
  } catch {
    return null
  }
})
const ready = computed(() => step.value === 'category' || (!!account.value && (!quickExpense.value || enteredAmount.value !== null)))
const subtotalMismatch = computed(
  () => itemDrafts.value.length > 0 && subtotal.value !== null && enteredAmount.value !== null && subtotal.value !== enteredAmount.value,
)

watch(
  () => props.open,
  async (open) => {
    if (!open) {
      clearTimeout(autosaveTimer)
      cancelLocation()
      return
    }
    resetting = true
    const previous = props.previous
    kind.value = previous?.kind ?? props.initialKind ?? 'expense'
    title.value = previous?.title ?? ''
    const now = new Date()
    time.value = previous ? (previous.time ?? '') : `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`
    editSession = previous ? createEditSession(previous, (input, baseline) => budget.saveTransaction(input, baseline)) : undefined
    toAccountId.value = previous?.toAccountId ?? ''
    step.value = previous ? 'details' : kind.value === 'expense' ? 'place' : 'amount'
    categoryPlace.value = undefined
    categoryChosenBeforeAmount.value = false
    categoryFromAmount.value = false
    calculator.value = false
    expression.value = ''
    calculatorResult.value = null
    const latest = latestTransaction(kind.value)
    accountId.value =
      previous?.accountId ??
      sensibleId(props.initialAccountId ?? '', accounts.value) ??
      sensibleId(rememberedAccountId, accounts.value) ??
      latest?.accountId ??
      accounts.value[0]?.id ??
      ''
    categoryId.value = previous?.categoryId ?? ''
    placeId.value = previous?.placeId ?? ''
    suggestedPlaceId.value = ''
    const valueCurrency = previous ? accountCurrency(budget.data.value, previous.accountId) : currency.value
    amount.value = previous ? amountInput(previous.amount, valueCurrency) : ''
    confirmedAmount.value = amount.value
    replaceAmount = false
    date.value = previous?.date ?? localDate()
    note.value = previous?.note ?? ''
    itemDrafts.value = previous?.items.map((item) => purchaseItemDraft(item, valueCurrency)) ?? []
    existingAttachments.value = [...(previous?.attachments ?? [])]
    removedAttachments.value = []
    photoFiles.value = []
    fiscalReceipt.value = previous?.fiscalReceipt ?? null
    locationState.value = previous?.placeId ? 'selected' : 'idle'
    currentLocation.value = null
    addingPlace.value = false
    newPlaceName.value = ''
    detailsOpen.value = false
    error.value = null
    savedSnapshot.value = snapshot()
    resetting = false
    if (!previous && kind.value === 'expense' && places.value.length) void suggestWithPermission()
    await nextTick()
    const input = amountElement.value?.$el
    if (!slots.keypad && input instanceof HTMLInputElement) input.focus()
  },
  { immediate: true },
)

watch(step, async (next, previous) => {
  if (!props.open) return
  await nextTick()
  if (next === 'amount' && !slots.keypad) document.getElementById('budget-transaction-amount')?.focus()
  if (next === 'category') document.querySelector<HTMLButtonElement>('#budget-transaction-form button')?.focus()
  if (!slots.keypad && previous === 'amount' && next === 'details') amountElement.value?.$el.focus()
})

watch(kind, (next) => {
  if (resetting) return
  if (!props.previous && next === 'expense' && !placeId.value && places.value.length) void suggestWithPermission()
  if (next !== 'expense') cancelLocation()
  if (!props.previous) {
    if (next === 'expense') calculator.value = false
    step.value = next === 'expense' ? 'place' : 'amount'
    categoryPlace.value = undefined
    categoryChosenBeforeAmount.value = false
  }
})

function sensibleId<T extends { id: string }>(id: string, values: readonly T[]): string | undefined {
  return values.some((entry) => entry.id === id) ? id : undefined
}

function latestTransaction(transactionKind: TransactionKind): BudgetTransaction | undefined {
  return budget.data.value.transactions.reduce<BudgetTransaction | undefined>((latest, entry) => {
    if (entry.kind !== transactionKind) return latest
    return !latest || entry.date >= latest.date ? entry : latest
  }, undefined)
}

function cancelLocation(): void {
  locationRun++
  locationController?.abort()
  locationController = null
  if (locationState.value === 'locating') locationState.value = 'idle'
}

async function suggestWithPermission(): Promise<void> {
  const run = locationRun
  try {
    const permission = await navigator.permissions.query({ name: 'geolocation' })
    if (permission.state === 'granted' && props.open && run === locationRun) await findNearbyPlace()
  } catch {
    // Unsupported permission queries leave the explicit location action available.
  }
}

async function findNearbyPlace(): Promise<void> {
  cancelLocation()
  const run = ++locationRun
  const controller = new AbortController()
  locationController = controller
  locationState.value = 'locating'
  try {
    const point = await budget.locate({ signal: controller.signal })
    if (run !== locationRun || !props.open) return
    currentLocation.value = point
    const match = nearestKnownPlace(point, places.value)
    if (match) {
      suggestedPlaceId.value = match.place.id
      locationState.value = 'matched'
    } else {
      suggestedPlaceId.value = ''
      locationState.value = 'choose'
    }
  } catch (cause) {
    if (run !== locationRun || controller.signal.aborted) return
    logger.info('[budget] current place was not available', cause)
    locationState.value = 'unavailable'
  } finally {
    if (run === locationRun) locationController = null
  }
}

async function saveInlinePlace(): Promise<void> {
  if (pending.value) return
  cancelLocation()
  const name = newPlaceName.value.trim()
  if (!name) {
    error.value = t('transaction.placeNameRequired')
    return
  }
  try {
    savingPlace.value = true
    error.value = null
    const saved = await budget.savePlace({
      name,
      latitude: currentLocation.value?.latitude ?? null,
      longitude: currentLocation.value?.longitude ?? null,
    })
    addingPlace.value = false
    choosePlace(saved.id, saved)
  } catch (cause) {
    logger.error('[budget] could not save place', cause)
    error.value = errorMessage(cause)
  } finally {
    savingPlace.value = false
  }
}

function choosePlace(id: string, saved?: BudgetPlace): void {
  cancelLocation()
  placeId.value = id
  suggestedPlaceId.value = ''
  locationState.value = 'selected'
  error.value = null
  const selected = saved ?? places.value.find((entry) => entry.id === id)
  if (!selected) {
    if (step.value === 'place') {
      categoryId.value = ''
      categoryChosenBeforeAmount.value = false
      step.value = 'amount'
    }
    return
  }
  categoryId.value = selected.categoryId ?? ''
  categoryChosenBeforeAmount.value = !!selected.categoryId
  const destination = step.value === 'place' ? 'amount' : 'details'
  if (stepAfterPlace(selected.categoryId) === 'category') {
    categoryPlace.value = selected
    placeCategoryReturn.value = destination
    step.value = 'category'
  } else step.value = destination
}

function toggleAddingPlace(): void {
  cancelLocation()
  addingPlace.value = !addingPlace.value
  if (addingPlace.value && !currentLocation.value) void findNearbyPlace()
}

function removeExistingPhoto(attachment: BudgetAttachment): void {
  existingAttachments.value = existingAttachments.value.filter((entry) => entry.id !== attachment.id)
  removedAttachments.value.push(attachment)
}

function updatePhotoFiles(files: File[]): void {
  for (const [file, attachment] of uploaded) {
    if (files.includes(file)) continue
    uploaded.delete(file)
    void discardPhoto(attachment)
  }
  photoFiles.value = files
}

async function discardPhoto(attachment: BudgetAttachment): Promise<void> {
  try {
    await budget.discardReceiptPhoto(attachment)
  } catch (cause) {
    logger.warn('[budget] could not discard unused receipt photo', cause)
  }
}

async function discardUploaded(): Promise<void> {
  const attachments = [...uploaded.values()]
  uploaded.clear()
  await Promise.all(attachments.map(discardPhoto))
}

async function handleOpen(open: boolean): Promise<void> {
  if (open) {
    emit('update:open', true)
    return
  }
  if (pending.value) return
  if (quickExpense.value && dirty.value) {
    modals.openConfirmModal({
      title: t('transaction.discardPurchase'),
      labels: { confirm: t('transaction.discardDraft'), cancel: t('transaction.keepEditing') },
      confirmProps: { danger: true },
      onConfirm: discard,
    })
    return
  }
  if (props.previous && step.value === 'amount') amount.value = confirmedAmount.value
  if (props.previous && dirty.value) {
    await save()
    if (error.value || dirty.value) return
  }
  cancelLocation()
  clearTimeout(autosaveTimer)
  void discardUploaded()
  emit('update:open', false)
}

function clearFiscalReceipt(): void {
  modals.openConfirmModal({
    title: t('transaction.removeFiscalReceipt'),
    children: t('transaction.unlinkFiscal'),
    labels: { confirm: t('transaction.removeFiscalReceipt'), cancel: t('common.cancel') },
    confirmProps: { danger: true },
    onConfirm: () => {
      fiscalReceipt.value = null
      error.value = null
    },
  })
}
function changeKind(next: TransactionKind): void {
  if (
    next === 'transfer' &&
    (placeId.value || itemDrafts.value.length || existingAttachments.value.length || photoFiles.value.length || fiscalReceipt.value)
  ) {
    modals.openConfirmModal({
      title: t('transaction.convertTransfer'),
      children: t('transaction.convertTransferBody'),
      labels: { confirm: t('transaction.convertTransfer'), cancel: t('common.cancel') },
      confirmProps: { danger: true },
      onConfirm: () => {
        placeId.value = ''
        itemDrafts.value = []
        fiscalReceipt.value = null
        removedAttachments.value.push(...existingAttachments.value)
        existingAttachments.value = []
        updatePhotoFiles([])
        kind.value = next
      },
    })
  } else kind.value = next
}
function editAmount(): void {
  if (saving.value) return
  confirmedAmount.value = amount.value
  replaceAmount = true
  step.value = 'amount'
  void nextTick(() => {
    const input = document.getElementById('budget-transaction-amount') as HTMLInputElement | null
    if (!slots.keypad) {
      input?.focus()
      input?.select()
    }
  })
}
function discard(): void {
  clearTimeout(autosaveTimer)
  cancelLocation()
  void discardUploaded()
  emit('update:open', false)
}

async function save(): Promise<void> {
  if (saving.value) return
  clearTimeout(autosaveTimer)
  cancelLocation()
  error.value = null
  if (!account.value) {
    error.value = t('transaction.accountRequired')
    return
  }
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date.value)) {
    error.value = t('transaction.dateInvalid')
    return
  }
  try {
    const minor = parseAmount(amount.value, currency.value)
    if (minor <= 0) {
      error.value = t('transaction.amountPositive')
      return
    }
    const items = purchaseItems(itemDrafts.value, currency.value)
    if (fiscalReceipt.value && (currency.value !== 'RUB' || fiscalReceipt.value.total !== minor)) {
      error.value = t('transaction.receiptMismatch')
      return
    }
    saving.value = true
    for (const file of photoFiles.value) {
      if (!uploaded.has(file)) uploaded.set(file, await budget.addReceiptPhoto(file))
    }
    const attachments = [
      ...existingAttachments.value,
      ...photoFiles.value.map((file) => uploaded.get(file)).filter((entry): entry is BudgetAttachment => !!entry),
    ]
    const input = {
      accountId: account.value.id,
      categoryId: category.value?.id ?? null,
      title: title.value.trim(),
      time: time.value || null,
      toAccountId: kind.value === 'transfer' ? toAccountId.value || null : null,
      kind: kind.value,
      amount: minor,
      date: date.value,
      note: note.value.trim(),
      placeId: place.value?.id ?? null,
      items,
      attachments,
      fiscalReceipt: fiscalReceipt.value,
    }
    if (editSession) await editSession.save(input)
    else await budget.saveTransaction(input)
    rememberedAccountId = account.value.id
    existingAttachments.value = attachments
    photoFiles.value = []
    uploaded.clear()
    await Promise.all(removedAttachments.value.map(discardPhoto))
    removedAttachments.value = []
    savedSnapshot.value = snapshot()
    if (!props.previous) emit('update:open', false)
    emit('saved')
  } catch (cause) {
    logger.error('[budget] could not save transaction', cause)
    error.value = errorMessage(cause)
  } finally {
    saving.value = false
  }
}

function press(key: string): void {
  if (saving.value) return
  if (calculator.value) {
    expression.value = appendAmountKey(
      expression.value,
      key,
      calculatorResult.value === null ? null : amountInput(calculatorResult.value, currency.value),
    )
    calculatorResult.value = null
  } else {
    amount.value = appendAmountKey(replaceAmount ? '' : amount.value, key, null)
    replaceAmount = false
  }
}
function evaluate(): void {
  try {
    calculatorResult.value = calculate(expression.value, currency.value)
    error.value = null
  } catch {
    calculatorResult.value = null
    error.value = t('transaction.calculatorInvalid')
  }
}
function openCalculator(): void {
  calculator.value = true
  expression.value = amount.value
  calculatorResult.value = null
}
function useResult(): void {
  if (calculatorResult.value === null) return
  amount.value = amountInput(calculatorResult.value, currency.value)
  calculator.value = false
  error.value = null
}
function next(): void {
  if (pending.value || step.value === 'place') return
  if (quickExpense.value && step.value === 'amount') {
    void save()
    return
  }
  if (step.value === 'amount') {
    try {
      if (parseAmount(amount.value, currency.value) <= 0) throw new Error(t('transaction.amountPositive'))
      error.value = null
      confirmedAmount.value = amount.value
      step.value = stepAfterAmount(kind.value, !!props.previous, categoryChosenBeforeAmount.value)
    } catch (cause) {
      error.value = errorMessage(cause)
    }
  } else selectCategory('')
}
async function selectCategory(id: string): Promise<void> {
  if (pending.value) return
  error.value = null
  if (categoryPlace.value) {
    savingPlace.value = true
    try {
      await budget.savePlace({ ...categoryPlace.value, categoryId: id || null }, categoryPlace.value)
      categoryId.value = id
      categoryChosenBeforeAmount.value = true
      categoryPlace.value = undefined
      step.value = placeCategoryReturn.value
    } catch (cause) {
      error.value = errorMessage(cause)
    } finally {
      savingPlace.value = false
    }
  } else {
    categoryId.value = id
    step.value = categoryFromAmount.value ? 'amount' : 'details'
    categoryFromAmount.value = false
  }
  if (step.value === 'details' && !slots.keypad) void nextTick(() => document.getElementById('budget-transaction-title')?.focus())
}
function editCategory(): void {
  categoryFromAmount.value = quickExpense.value && step.value === 'amount'
  categoryPlace.value = undefined
  step.value = 'category'
}
function back(): void {
  if (pending.value) return
  if (calculator.value) {
    calculator.value = false
    error.value = null
    return
  }
  if (step.value === 'category' && categoryPlace.value) {
    categoryPlace.value = undefined
    step.value = placeCategoryReturn.value === 'details' ? 'details' : 'place'
  } else if (quickExpense.value && step.value === 'category') {
    step.value = categoryFromAmount.value ? 'amount' : 'details'
    categoryFromAmount.value = false
  } else if (props.previous) {
    if (step.value === 'amount') amount.value = confirmedAmount.value
    step.value = 'details'
  } else if (step.value === 'amount' && kind.value === 'expense') step.value = 'place'
  else if (step.value === 'details' && kind.value !== 'transfer' && !categoryChosenBeforeAmount.value && !quickExpense.value)
    step.value = 'category'
  else step.value = 'amount'
}
function submit(): void {
  if (calculator.value) {
    evaluate()
    return
  }
  if (step.value === 'place') {
    if (addingPlace.value) void saveInlinePlace()
    return
  }
  if (step.value !== 'details') next()
  else void save()
}
function snapshot(): string {
  return JSON.stringify([
    kind.value,
    accountId.value,
    categoryId.value,
    toAccountId.value,
    amount.value,
    title.value,
    date.value,
    time.value,
    note.value,
    placeId.value,
    itemDrafts.value,
    existingAttachments.value,
    photoFiles.value.map((file) => [file.name, file.size, file.lastModified]),
    fiscalReceipt.value,
  ])
}
const dirty = computed(() => savedSnapshot.value !== snapshot())
watch([() => snapshot(), step], () => {
  clearTimeout(autosaveTimer)
  if (!resetting && props.open && props.previous && dirty.value && step.value === 'details' && !saving.value) {
    autosaveTimer = setTimeout(() => void save(), 450)
  }
})
onBeforeUnmount(() => {
  clearTimeout(autosaveTimer)
  cancelLocation()
  void discardUploaded()
})
async function duplicate(): Promise<void> {
  if (saving.value || !editSession) return
  clearTimeout(autosaveTimer)
  if (dirty.value) {
    await save()
    if (error.value) return
  }
  saving.value = true
  try {
    const now = new Date()
    await budget.duplicateTransaction(editSession.current, {
      date: localDate(),
      time: `${String(now.getHours()).padStart(2, '0')}:${String(now.getMinutes()).padStart(2, '0')}`,
    })
    emit('saved')
    emit('update:open', false)
  } catch (cause) {
    error.value = errorMessage(cause)
  } finally {
    saving.value = false
  }
}
function confirmRemove(): void {
  if (saving.value || !editSession) return
  modals.openConfirmModal({
    title: t('transaction.removeQuestion'),
    children: t('transaction.removeDescription'),
    labels: { confirm: t('transaction.remove'), cancel: t('common.cancel') },
    confirmProps: { danger: true },
    onConfirm: () => void remove(),
  })
}
async function remove(): Promise<void> {
  if (saving.value || !editSession) return
  clearTimeout(autosaveTimer)
  saving.value = true
  try {
    await budget.removeTransaction(editSession.current)
    emit('saved')
    emit('update:open', false)
  } catch (cause) {
    error.value = errorMessage(cause)
  } finally {
    saving.value = false
  }
}
useBackStack(
  () => !!slots.keypad && props.open && canBack.value,
  () => {
    back()
    if (canBack.value) return false
  },
)

defineExpose({
  choosePlace,
  save,
  next,
  back,
  handleOpen,
  step,
  quickExpense,
  place,
  saving: pending,
  ready,
  calculator,
  dirty,
  error,
  canBack,
})
</script>

<template>
  <form data-testid="budget-entry" id="budget-transaction-form" class="form" :class="{ capture: mobileCreate, 'capture-amount': mobileCreate && step === 'amount' && !calculator }" @submit.prevent="submit">
    <Segmented v-if="step === 'place' || (mobileCreate && step === 'amount' && !quickExpense)" :model-value="kind" :options="kindOptions" :aria-label="t('transaction.typeLabel')" stretch :disabled="pending" @update:model-value="changeKind($event as TransactionKind)" />
    <template v-if="step === 'place'">
      <h2 v-if="mobileCreate" class="step-title">{{ t('transaction.placeFirst') }}</h2>
      <p v-else class="hint">{{ t('transaction.placeFirst') }}</p>
      <Button v-if="!mobileCreate && suggestedPlace" variant="secondary" :disabled="pending" @click="choosePlace(suggestedPlace.id)"><Icon name="lu:map-pin" />{{ t('transaction.recognized', { name: suggestedPlace.name }) }}</Button>
      <p v-if="locationState === 'locating'" class="hint" role="status">{{ t('transaction.locating') }}</p>
      <p v-else-if="locationState === 'unavailable'" class="hint" role="status">{{ t('transaction.locationUnavailable') }}</p>
      <div :class="mobileCreate ? 'edge' : 'form'">
        <Row v-for="entry in placeRows" :key="entry.id" as="button" type="button" icon="lu:map-pin" :label="entry.name" :hint="entry.id === nearbyPlace?.id ? t('transaction.nearby') : undefined" :next="mobileCreate" :list="mobileCreate" :disabled="pending" @click="choosePlace(entry.id)" />
        <template v-if="mobileCreate">
          <Row v-if="!nearbyPlace" as="button" type="button" list icon="lu:locate-fixed" :label="t('transaction.useNearby')" :disabled="pending || locationState === 'locating'" @click="findNearbyPlace" />
          <Row as="button" type="button" list icon="lu:plus" :label="t('transaction.addPlace')" :disabled="pending" @click="toggleAddingPlace" />
        </template>
      </div>
      <div v-if="!mobileCreate" class="actions">
        <Button variant="secondary" :disabled="pending" @click="toggleAddingPlace">{{ t('transaction.addPlace') }}</Button>
        <Button variant="ghost" :disabled="pending || locationState === 'locating'" @click="findNearbyPlace">{{ t('transaction.useNearby') }}</Button>
      </div>
      <div v-if="addingPlace" class="form">
        <Field :label="t('transaction.newPlaceName')" for="budget-entry-place-name"><Input id="budget-entry-place-name" v-model="newPlaceName" autocomplete="off" :disabled="pending" /></Field>
        <Button variant="secondary" :disabled="pending" @click="saveInlinePlace">{{ savingPlace ? t('common.saving') : t('transaction.savePlace') }}</Button>
      </div>
      <Button v-if="!mobileCreate" variant="ghost" :disabled="pending" @click="choosePlace('')">{{ t('transaction.noPlace') }}</Button>
    </template>
    <template v-else-if="step === 'amount'">
      <div v-if="mobileCreate" class="amount-band edge">
        <label for="budget-transaction-amount" class="caption">{{ calculator ? t('transaction.calculator') : t('transaction.amount') }}</label>
        <div class="amount-line">
          <Input v-if="calculator" id="budget-transaction-amount" v-model="expression" variant="title" inputmode="none" autocomplete="off" :disabled="saving" @update:model-value="calculatorResult = null" />
          <Input v-else id="budget-transaction-amount" ref="amountElement" v-model="amount" variant="title" inputmode="none" autocomplete="off" placeholder="0" :disabled="saving" />
          <span class="currency">{{ currency }}</span>
          <IconButton v-if="!calculator" size="xl" icon="lu:calculator" :aria-label="t('transaction.calculator')" @click="openCalculator" />
        </div>
      </div>
      <Button v-if="!mobileCreate && !previous && kind === 'expense'" variant="ghost" :disabled="pending" @click="step = 'place'"><Icon name="lu:map-pin" />{{ place?.name ?? t('transaction.noPlace') }}<template v-if="category"> · {{ category.name }}</template></Button>
      <TransactionChoice :class="{ edge: mobileCreate }" :title="t('transaction.account')" :options="accountOptions" :value="accountId" :row-icon="mobileCreate ? 'lu:wallet' : undefined" :label="mobileCreate ? (account?.name ?? t('transaction.chooseAccount')) : `${account?.name ?? t('transaction.chooseAccount')} · ${currency}`" :disabled="saving || !accounts.length" @select="accountId = $event">
        <Button v-if="!accounts.length" variant="secondary" @click="accountOpen = true">{{ t('accounts.createFirst') }}</Button>
      </TransactionChoice>
      <Row v-if="mobileCreate && kind === 'expense' && place && !quickExpense" class="edge" as="button" type="button" icon="lu:map-pin" :label="place.name" :hint="category?.name" next :disabled="pending" @click="step = 'place'" />
      <template v-if="quickExpense && !calculator">
        <Row class="edge" as="button" type="button" :icon="category?.icon || 'lu:tag'" :label="t('transaction.category')" next :disabled="pending" @click="editCategory"><span class="choice-value">{{ category?.name ?? t('transaction.skipCategory') }}</span></Row>
        <Row class="edge" as="button" type="button" icon="lu:list" :label="t('transaction.details')" next :disabled="pending" @click="detailsOpen = true; step = 'details'" />
      </template>
      <Segmented v-if="!mobileCreate" :model-value="kind" :options="kindOptions" :aria-label="t('transaction.typeLabel')" stretch :disabled="saving" @update:model-value="changeKind($event as TransactionKind)" />
      <Field v-if="!mobileCreate" :label="calculator ? t('transaction.calculator') : t('transaction.amount')" for="budget-transaction-amount">
        <Input v-if="calculator" id="budget-transaction-amount" v-model="expression" :inputmode="slots.keypad ? 'none' : 'text'" autocomplete="off" :disabled="saving" @update:model-value="calculatorResult = null" />
        <Input v-else id="budget-transaction-amount" ref="amountElement" v-model="amount" variant="title" :inputmode="slots.keypad ? 'none' : 'decimal'" autocomplete="off" placeholder="0" :disabled="saving" />
      </Field>
      <div v-if="calculator" class="actions">
        <Button v-for="operator in ['+', '-', '*', '/', '(', ')']" :key="operator" variant="secondary" @click="press(operator)">{{ operator }}</Button>
        <Button variant="secondary" @click="evaluate">=</Button>
        <Button variant="secondary" @click="expression = ''; calculatorResult = null">{{ t('transaction.clear') }}</Button>
      </div>
      <Button v-if="!mobileCreate && !calculator" variant="ghost" @click="openCalculator"><Icon name="lu:calculator" />{{ t('transaction.calculator') }}</Button>
      <div v-if="slots.keypad" class="keypad"><slot name="keypad" :press="press" :disabled="saving" /></div>
      <template v-if="calculator">
        <output v-if="calculatorResult !== null" class="result">{{ money(calculatorResult, currency) }}</output>
        <Button :disabled="calculatorResult === null" @click="useResult">{{ t('transaction.useResult') }}</Button>
      </template>
    </template>
    <template v-else-if="step === 'category'">
      <div v-if="mobileCreate" class="summary-band edge">
        <span v-if="enteredAmount && !categoryPlace" class="caption">{{ money(enteredAmount, currency) }}</span>
        <h2 class="step-title">{{ categoryPlace ? t('transaction.placeCategory', { name: categoryPlace.name }) : t('transaction.category') }}</h2>
      </div>
      <p v-else-if="categoryPlace" class="hint">{{ t('transaction.placeCategory', { name: categoryPlace.name }) }}</p>
      <Button v-if="!mobileCreate" variant="ghost" :disabled="pending" @click="categoryOpen = true">{{ t('categories.new') }}</Button>
      <div :class="mobileCreate ? 'edge' : 'form'">
        <Row v-for="entry in categories" :key="entry.id" as="button" type="button" :list="mobileCreate" :checked="mobileCreate && categoryId === entry.id" :disabled="pending" @click="selectCategory(entry.id)">
          <Icon :name="entry.icon" :style="mobileCreate ? { color: `var(--${entry.tone}-11, var(--gray-11))` } : undefined" />{{ entry.name }}
        </Row>
        <Row v-if="mobileCreate" as="button" type="button" list icon="lu:plus" :label="t('categories.new')" :disabled="pending" @click="categoryOpen = true" />
      </div>
    </template>
    <template v-else>
      <div v-if="mobileCreate" class="summary-band edge">
        <span class="caption">{{ t(`common.${kind}`) }}</span>
        <Button variant="ghost" class="review-amount" :disabled="saving" @click="editAmount">{{ money(enteredAmount ?? 0, currency) }}<Icon name="lu:pencil" :size="16" /></Button>
      </div>
      <Button v-else ref="amountElement" variant="ghost" class="amount-summary" :aria-disabled="saving" @click="editAmount">{{ money(enteredAmount ?? 0, currency) }}<Icon name="lu:pencil" /></Button>
      <Field :label="t('transaction.title')" for="budget-transaction-title"><Input id="budget-transaction-title" v-model="title" :disabled="saving" autocomplete="off" /></Field>
      <TransactionChoice :class="{ edge: mobileCreate }" :title="t('transaction.account')" :options="accountOptions" :value="accountId" :row-icon="mobileCreate ? 'lu:wallet' : undefined" :label="mobileCreate ? (account?.name ?? t('transaction.chooseAccount')) : `${account?.name ?? t('transaction.chooseAccount')} · ${currency}`" :disabled="saving || !accounts.length" @select="accountId = $event" />
      <TransactionChoice :class="{ edge: mobileCreate }" v-if="kind === 'transfer'" :row-icon="mobileCreate ? 'lu:arrow-right-left' : undefined" :title="t('transaction.toAccount')" :options="recipients" :value="toAccountId" :label="recipients.find(entry => entry.id === toAccountId)?.name ?? t('transaction.chooseAccount')" :disabled="saving || !recipients.length" @select="toAccountId = $event">
        <p v-if="!recipients.length" class="hint">{{ t('transaction.noRecipient') }}</p>
        <Button variant="ghost" :disabled="saving" @click="accountOpen = true">{{ t('accounts.new') }}</Button>
      </TransactionChoice>
      <Row v-else-if="mobileCreate" class="edge" as="button" type="button" :icon="category?.icon || 'lu:tag'" :label="t('transaction.category')" next :disabled="saving" @click="editCategory"><span class="choice-value">{{ category?.name ?? t('transaction.skipCategory') }}</span></Row>
      <Button v-else variant="secondary" :disabled="saving" @click="editCategory">{{ category?.name ?? t('transaction.skipCategory') }}<Icon name="lu:chevron-down" /></Button>
      <Row v-if="mobileCreate" class="edge" as="button" type="button" icon="lu:list" :label="t('transaction.details')" :aria-expanded="detailsOpen" @click="detailsOpen = !detailsOpen"><Icon :name="detailsOpen ? 'lu:chevron-up' : 'lu:chevron-down'" :size="16" /></Row>
      <Button v-else variant="ghost" :active="detailsOpen" @click="detailsOpen = !detailsOpen">{{ detailsOpen ? t('transaction.hideDetails') : t('transaction.details') }}<Icon :name="detailsOpen ? 'lu:chevron-up' : 'lu:chevron-down'" /></Button>
      <template v-if="detailsOpen">
        <Field :label="t('transaction.date')" for="budget-transaction-date"><Input id="budget-transaction-date" v-model="date" type="date" :disabled="saving" /></Field>
        <Field :label="t('transaction.time')" for="budget-transaction-time"><Input id="budget-transaction-time" v-model="time" type="time" :disabled="saving" /></Field>
        <Field :label="t('transaction.note')" for="budget-transaction-note"><Input id="budget-transaction-note" v-model="note" :disabled="saving" /></Field>
        <template v-if="kind !== 'transfer'">
        <TransactionChoice :title="t('transaction.place')" :options="placeOptions" :value="placeId" :label="place?.name ?? t('transaction.choosePlace')" :disabled="saving || !places.length" @select="choosePlace">
          <div class="actions">
            <Button variant="ghost" :disabled="saving || locationState === 'locating'" @click="findNearbyPlace">{{ locationState === 'locating' ? t('transaction.locating') : t('transaction.useNearby') }}</Button>
            <Button variant="ghost" :disabled="saving" @click="toggleAddingPlace">{{ t('transaction.addPlace') }}</Button>
          </div>
          <Button v-if="locationState === 'matched' && suggestedPlace" variant="secondary" :disabled="saving" @click="choosePlace(suggestedPlace.id)">{{ t('transaction.recognized', { name: suggestedPlace.name }) }}</Button>
          <p v-else-if="locationState === 'unavailable'" class="hint">{{ t('transaction.locationUnavailable') }}</p>
          <div v-if="addingPlace" class="form">
            <Input v-model="newPlaceName" :aria-label="t('transaction.newPlaceName')" :disabled="saving || savingPlace" />
            <Button variant="secondary" :disabled="saving || savingPlace" @click="saveInlinePlace">{{ t('transaction.savePlace') }}</Button>
          </div>
        </TransactionChoice>
        <PurchaseItemsEditor v-model="itemDrafts" :currency="currency" :disabled="saving" />
        <template v-if="subtotalMismatch">
          <p class="hint" role="status">{{ t('transaction.mismatch', { items: money(subtotal ?? 0, currency), amount: money(enteredAmount ?? 0, currency) }) }}</p>
          <Button variant="secondary" :disabled="saving" @click="amount = amountInput(subtotal!, currency)">{{ t('transaction.useItemsTotal') }}</Button>
        </template>
        <ReceiptPhotosEditor :existing="existingAttachments" :files="photoFiles" :disabled="saving" @update:files="updatePhotoFiles" @remove-existing="removeExistingPhoto" />
        <template v-if="fiscalReceipt">
          <p class="hint">{{ t('transaction.legacyFiscal', { fn: fiscalReceipt.fn, fd: fiscalReceipt.fd, fp: fiscalReceipt.fp }) }}</p>
          <Button variant="secondary" :disabled="saving" @click="clearFiscalReceipt">{{ t('transaction.removeFiscalReceipt') }}</Button>
        </template>
        </template>
      </template>
    </template>
    <div v-if="previous && step === 'details'" class="actions">
      <Button variant="secondary" :disabled="saving" @click="duplicate">{{ t('transaction.duplicate') }}</Button>
      <Button variant="danger" :disabled="saving" @click="confirmRemove">{{ t('transaction.remove') }}</Button>
    </div>
    <p v-if="previous && !error" class="hint" role="status">{{ saving || dirty ? t('common.saving') : t('transaction.savedLocally') }}</p>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
    <Button v-if="previous && error && dirty" variant="secondary" :disabled="saving" @click="discard">{{ t('transaction.discard') }}</Button>
  </form>
  <CategoryDialog v-model:open="categoryOpen" @saved="selectCategory($event.id)" />
  <AccountDialog v-model:open="accountOpen" @saved="kind === 'transfer' && step === 'details' ? toAccountId = $event.id : accountId = $event.id" />
</template>

<style scoped>
.form { display: flex; flex-direction: column; gap: 16px; min-width: 0; }
.actions { display: flex; flex-wrap: wrap; gap: 8px; }
.hint, .error { margin: 0; font-size: var(--font-size-sm); line-height: var(--line-height-normal); }
.hint { color: var(--gray-11); }
.error { color: var(--danger-11); }
.amount-summary, .result { font-size: var(--font-size-xl); font-variant-numeric: tabular-nums; }
.amount-summary { align-self: flex-start; }
:global(.body-content:has(> #budget-transaction-form.capture-amount)) { display: grid; }
.capture-amount .keypad { margin-top: auto; }
.capture { gap: var(--space-2); }
.capture .edge { margin-inline: -16px; width: auto; }
.step-title { margin: 0; font-size: var(--font-size-lg); font-weight: var(--font-weight-semibold); }
.capture > .step-title { margin-block: var(--space-2); }
.amount-band, .summary-band { background: var(--gray-3); padding: 12px 16px; }
.caption, .currency { color: var(--gray-11); font-size: var(--font-size-sm); }
.amount-line { display: flex; align-items: center; gap: var(--space-2); }
.amount-line input { flex: 1; min-width: 0; font-variant-numeric: tabular-nums; }
.currency { flex: none; }
.choice-value { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--gray-11); }
.review-amount { width: 100%; justify-content: space-between; padding-inline: 0; color: var(--gray-12); font-size: var(--font-size-2xl); font-weight: var(--font-weight-semibold); font-variant-numeric: tabular-nums; }
</style>
