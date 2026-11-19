<script setup lang="ts">
import { Badge, Button, ConcealedValue, Field, Input, PageLayout, Row, Switch } from '@arxhub/uikit/core'
import { ref, useId } from 'vue'
import { t } from '../i18n/messages'

const id = useId()
const title = ref('Планы на неделю')
const enabled = ref(true)
</script>

<template>
  <PageLayout :title="t('controls')" :description="t('controlsDescription')">
    <div class="sections">
      <section :aria-labelledby="`${id}-buttons`">
        <h2 :id="`${id}-buttons`">{{ t('actions') }}</h2>
        <div class="actions">
          <Button>{{ t('save') }}</Button>
          <Button variant="secondary">{{ t('cancel') }}</Button>
          <Button variant="ghost" icon="lu:plus">{{ t('add') }}</Button>
          <Button variant="danger">{{ t('delete') }}</Button>
          <Button disabled>{{ t('unavailable') }}</Button>
        </div>
      </section>
      <section :aria-labelledby="`${id}-fields`">
        <h2 :id="`${id}-fields`">{{ t('fields') }}</h2>
        <Field :label="t('name')" :for="`${id}-example-title`" :error="title.trim() ? null : t('enterName')">
          <Input :id="`${id}-example-title`" v-model="title" :invalid="!title.trim()" />
        </Field>
        <Switch v-model="enabled" :label="t('showInNavigation')" />
      </section>
      <section :aria-labelledby="`${id}-concealed`">
        <h2 :id="`${id}-concealed`">{{ t('concealedValues') }}</h2>
        <div class="actions">
          <ConcealedValue>1234</ConcealedValue>
          <ConcealedValue>{{ t('examplePrivateText') }}</ConcealedValue>
        </div>
      </section>
      <section :aria-labelledby="`${id}-rows`">
        <h2 :id="`${id}-rows`">{{ t('rows') }}</h2>
        <Row as="button" icon="lu:folder" :label="t('personal')" :detail="t('personalDetail')" selected />
        <Row as="button" icon="lu:folder" :label="t('work')" :detail="t('workDetail')" />
        <div class="actions">
          <Badge variant="success">{{ t('saved') }}</Badge>
          <Badge variant="warning">{{ t('offline') }}</Badge>
          <Badge variant="danger">{{ t('error') }}</Badge>
        </div>
      </section>
    </div>
  </PageLayout>
</template>

<style scoped>
.sections { display: grid; gap: 32px; max-width: 720px; }
section { display: grid; gap: 16px; }
h2 { font-size: var(--font-size-md); font-weight: var(--font-weight-semibold); }
.actions { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
</style>
