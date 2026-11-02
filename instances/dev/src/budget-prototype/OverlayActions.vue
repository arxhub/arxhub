<script setup lang="ts">
import { Button } from '@arxhub/uikit/core'
import type { Prototype } from './controller'
import { t } from './messages'

const { c } = defineProps<{ c: Prototype }>()
const s = c.state
</script>

<template>
  <Button v-if="s.overlay === 'amount'" data-testid="confirm-amount" @click="c.confirmAmount()">{{ t('confirm') }}</Button>
  <template v-else-if="s.overlay === 'calculator'">
    <Button variant="secondary" @click="c.evaluate()">{{ t('calculate') }}</Button>
    <Button :disabled="s.result === null" @click="c.useResult()">{{ t('set') }}</Button>
  </template>
  <template v-else-if="s.overlay === 'edit'">
    <Button v-if="c.existing()" variant="secondary" @click="c.open('more')">{{ t('more') }}</Button>
    <Button v-if="c.existing()" @click="c.back()">{{ t('back') }}</Button>
    <Button v-else :disabled="!c.validDraft()" data-testid="add-transaction" @click="c.add()">{{ t('add') }}</Button>
  </template>
  <template v-else-if="s.overlay === 'delete'">
    <Button variant="secondary" autofocus @click="c.back()">{{ t('cancel') }}</Button>
    <Button variant="danger" @click="c.remove()">{{ t('delete') }}</Button>
  </template>
  <template v-else-if="s.overlay === 'discard'">
    <Button variant="secondary" autofocus @click="c.back()">{{ t('keep') }}</Button><Button variant="danger" @click="c.open('')">{{ t('discardAction') }}</Button>
  </template>
  <Button v-else-if="s.overlay === 'newAccount' || s.overlay === 'newCategory'" :disabled="!s.formName.trim()" @click="c.saveEntity()">{{ t('save') }}</Button>
  <Button v-else-if="s.overlay === 'balance'" :disabled="c.balanceDelta() === null" @click="c.saveBalance()">{{ t('save') }}</Button>
</template>
