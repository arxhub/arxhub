<script setup lang="ts">
import { CodeMirrorEditor, CodeMirrorUiKey } from '@arxhub/plugin-codemirror/ui'
import { ArxEditorExtension, markdownToArx, serializeArxDocument } from '@arxhub/plugin-editor'
import { ArxEditor, ArxEditorUiKey } from '@arxhub/plugin-editor/ui'
import { HotkeysExtension } from '@arxhub/plugin-hotkeys'
import { emptySheet, serializeWorkbook, workbook } from '@arxhub/plugin-sheets'
import { SheetEditor, SheetsUiKey } from '@arxhub/plugin-sheets/ui'
import { provideHotkeysExtension } from '@arxhub/plugin-shell/ui'
import { onMounted, onUnmounted, provide, ref } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { fixtureLogger, localFiles, provideLocalDocuments } from './local-documents'

const hotkeys = new HotkeysExtension({ logger: fixtureLogger })
provideHotkeysExtension(hotkeys)
const dispatch = (event: KeyboardEvent) => hotkeys.dispatch(event)
onMounted(() => window.addEventListener('keydown', dispatch, true))
onUnmounted(() => window.removeEventListener('keydown', dispatch, true))

const props = defineProps<{ kind: 'editor' | 'codemirror' | 'sheets'; state: 'populated' | 'empty' | 'error' }>()
const note =
  props.state === 'empty'
    ? ''
    : '# Рабочая заметка\n\nЭто настоящий редактируемый буфер. Выделите текст, измените его и сохраните.\n\n- Обсудить дизайн\n- Проверить клавиатуру\n\n## Следующий шаг\n\nВсе данные остаются в памяти примера.'
const path = ref(props.kind === 'sheets' ? 'Расчёт.sheet' : props.kind === 'editor' ? 'Заметка.arx' : 'Заметка.md')
const extension = new ArxEditorExtension({ logger: fixtureLogger })
extension.seal()
const sheet = emptySheet()
if (props.state !== 'empty')
  Object.assign(sheet.cells, {
    A1: 'Статья',
    B1: 'Количество',
    C1: 'Цена',
    D1: 'Итого',
    A2: 'Бумага',
    B2: '3',
    C2: '250',
    D2: '=B2*C2',
    A3: 'Кофе',
    B3: '2',
    C3: '180',
    D3: '=B3*C3',
  })
const content =
  props.kind === 'sheets'
    ? serializeWorkbook(workbook(sheet))
    : props.kind === 'editor'
      ? serializeArxDocument(markdownToArx(note).doc, extension.kit.format)
      : note
const files = localFiles({ [path.value]: content }, props.state === 'error')
const changes = { subscribe: () => () => {} }
provideLocalDocuments(path, files)
provide(CodeMirrorUiKey, { files, logger: fixtureLogger })
provide(SheetsUiKey, { files, changes, logger: fixtureLogger })
provide(ArxEditorUiKey, { files, changes, logger: fixtureLogger, editor: extension })
const component = props.kind === 'editor' ? ArxEditor : props.kind === 'sheets' ? SheetEditor : CodeMirrorEditor
</script>

<template>
  <component :is="component" :path="path" />
  <ExampleOverlays />
</template>
