<script setup lang="ts">
import { type DiffResult, textDiff } from '@arxhub/plugin-diff'
import { DiffBand, DiffView, useDiffController } from '@arxhub/plugin-diff/ui'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { computed } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { t } from '../i18n/messages'

const props = defineProps<{ state: 'changed' | 'identical' }>()
const before = 'План проекта\n\nПодготовить макет\nПроверить поиск\nОпубликовать результат\n'
const after =
  props.state === 'identical'
    ? before
    : 'План проекта\n\nПодготовить интерактивный макет\nПроверить поиск\nПроверить доступность\nОпубликовать результат\n'
const result = computed<DiffResult>(() => ({
  pathname: 'План.txt',
  leftLabel: 'Сохранённая версия',
  rightLabel: 'Изменения',
  differ: 'text',
  model: textDiff(before, after),
  source: () => null,
}))
// biome-ignore lint/correctness/useHookAtTopLevel: Vue script setup is the component setup function
const controller = useDiffController(result)
// biome-ignore lint/correctness/useHookAtTopLevel: Vue script setup is the component setup function
const mobile = useShellFrame() === 'mobile'
</script>

<template>
  <div class="diff-example">
    <DiffView :result="result" :controller="controller" :title="t('pluginDiffTitle')" />
    <DiffBand v-if="mobile" :controller="controller" :title="t('pluginDiffTitle')" />
  </div>
  <ExampleOverlays />
</template>

<style scoped>
.diff-example {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
</style>
