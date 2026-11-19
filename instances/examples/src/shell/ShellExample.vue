<script setup lang="ts">
import { createEventBus } from '@arxhub/events'
import { ConsoleLogger } from '@arxhub/logger'
import { HotkeysExtension } from '@arxhub/plugin-hotkeys'
import { createPanelStore, StorePanelHost } from '@arxhub/plugin-panels'
import { type OpenedObject, ShellExtension, type TabType, Workspace, WorkspaceStorage } from '@arxhub/plugin-shell'
import { provideHotkeysExtension, provideNavigation } from '@arxhub/plugin-shell/ui'
import { DesktopShell } from '@arxhub/plugin-shell/ui-desktop'
import { MobileShell } from '@arxhub/plugin-shell/ui-mobile'
import { provideSyncUi, SyncActions, SyncStatus } from '@arxhub/plugin-sync/ui'
import { useShellFrame } from '@arxhub/uikit/hooks'
import { defineComponent, h, onBeforeUnmount, onMounted, ref } from 'vue'
import ControlsExample from '../controls/ControlsExample.vue'
import DirectoryDesktop from '../directory/DirectoryDesktop.vue'
import DirectoryMobile from '../directory/DirectoryMobile.vue'
import ShellNavigation from './ShellNavigation.vue'

const props = defineProps<{ empty?: boolean; initialApp?: TabType }>()
// biome-ignore lint/correctness/useHookAtTopLevel: Vue script setup is the component setup function
const frame = useShellFrame()
const logger = new ConsoleLogger({ name: 'Storybook shell' })
const shell = new ShellExtension({ logger })
const hotkeys = new HotkeysExtension({ logger })
const workspace = new Workspace({ types: shell.types, createPanels: () => new StorePanelHost(createPanelStore(createEventBus())) })
const memory = new Map<string, string>()
const storage = new WorkspaceStorage({
  workspace,
  storage: {
    getItem: (key) => memory.get(key) ?? null,
    setItem: (key, value) => {
      memory.set(key, value)
    },
    removeItem: (key) => {
      memory.delete(key)
    },
  },
})
shell.attachWorkspace(workspace, storage)
provideNavigation({ shell, workspace, storage, types: shell.types, status: shell.status })
provideHotkeysExtension(hotkeys)
function object(id: string): OpenedObject {
  return { key: id, title: id, component: ControlsExample, props: {}, snapshot: () => id }
}
const navigation = defineComponent({
  setup: () => () => h(ShellNavigation, { onOpen: (id: string) => void workspace.openObject('documents', { id }) }),
})
shell.types.register({
  id: 'documents',
  title: 'Документы',
  icon: 'lu:files',
  nav: { component: navigation, title: 'Каталог' },
  objects: {
    open: async ({ id }) => object(id),
    revive: async (snapshot) => object(String(snapshot)),
    label: (entry) => ({ title: entry.title }),
  },
  open: { title: 'Открытые документы' },
  bar: (active) => (active ? { name: active.title, icon: 'lu:file-text' } : null),
})
shell.types.register({
  id: 'collections',
  title: 'Коллекции',
  icon: 'lu:folder',
  content: frame === 'mobile' ? DirectoryMobile : DirectoryDesktop,
})
if (props.initialApp) {
  shell.types.register(props.initialApp)
  workspace.activateType(props.initialApp.id)
} else if (!props.empty) {
  void workspace.openObject('documents', { id: 'План недели' })
  void workspace.openObject('documents', { id: 'Рабочие заметки' })
} else workspace.activateType('documents')
const status = ref<'idle' | 'syncing' | 'error'>('idle')
const lastSynced = ref<Date | null>(new Date())
provideSyncUi({
  connected: ref(true),
  openSettings: () => workspace.activateType('collections'),
  sync: {
    status,
    lastSynced,
    lastConflicts: ref([]),
    lastUnresolved: ref([]),
    lastDecisions: ref([]),
    sync: async () => {
      lastSynced.value = new Date()
    },
  },
})
shell.status.register({ id: 'example-sync-status', kind: 'status', component: SyncStatus })
shell.status.register({ id: 'example-sync-actions', kind: 'action', component: SyncActions })
const dispatch = (event: KeyboardEvent) => hotkeys.dispatch(event)
onMounted(() => window.addEventListener('keydown', dispatch, true))
onBeforeUnmount(() => window.removeEventListener('keydown', dispatch, true))
const surface = frame === 'mobile' ? MobileShell : DesktopShell
</script>
<template><component :is="surface" /></template>
