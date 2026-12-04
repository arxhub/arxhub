<script setup lang="ts">
import type { LanguagePreference } from '@arxhub/i18n'
import {
  createPendingChanges,
  LanguageSettingsPage,
  SettingsSectionList,
  type SettingsUiContext,
  SettingsUiKey,
  SettingsWorkspace,
} from '@arxhub/plugin-settings/ui'
import { Type } from '@sinclair/typebox'
import { Value } from '@sinclair/typebox/value'
import { provide, ref, shallowRef } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'

const props = defineProps<{ state?: 'populated' | 'empty' | 'error'; navigation?: boolean; language?: boolean }>()
const preference = ref<LanguagePreference>('ru')
const changes = createPendingChanges()
const schema = Type.Object({
  title: Type.String({ title: 'Название пространства', default: 'Личные заметки', minLength: 1 }),
  autosave: Type.Boolean({ title: 'Автоматически сохранять', default: true }),
  retained: Type.Integer({ title: 'Хранить версий', default: 20, minimum: 1, maximum: 100 }),
})
let values: Record<string, unknown> = { title: 'Личные заметки', autosave: true, retained: 20 }
const sections: SettingsUiContext['settings']['sections'] = shallowRef(
  props.state === 'empty'
    ? []
    : [
        {
          id: 'workspace',
          title: 'Рабочее пространство',
          description: 'Настройка отображения и сохранения.',
          icon: 'lu:settings',
          schema,
          config: {
            async read(current) {
              if (props.state === 'error') throw new Error('Не удалось загрузить настройки')
              return Value.Parse(current, values)
            },
            async write(current, next) {
              values = Value.Parse(current, next)
            },
          },
        },
      ],
)
const activeId = ref<string | null>(sections.value[0]?.id ?? null)
const openedIds = ref<string[]>([])
provide(SettingsUiKey, {
  settings: {
    sections,
    activeId,
    openedIds,
    changes,
    open(id) {
      activeId.value = id
      if (!openedIds.value.includes(id)) openedIds.value.push(id)
    },
  },
  logError: () => {},
})
</script>
<template><ExampleOverlays /><LanguageSettingsPage v-if="language" :preference="preference" :set-preference="value => preference = value" /><SettingsSectionList v-else-if="navigation" marked /><SettingsWorkspace v-else /></template>
