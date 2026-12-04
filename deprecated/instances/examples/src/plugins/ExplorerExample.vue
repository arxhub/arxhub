<script setup lang="ts">
import type { FileTemplate, TreeNode } from '@arxhub/plugin-explorer'
import { ExplorerUiKey, type ExplorerUiServices, FileTreeView } from '@arxhub/plugin-explorer/ui'
import { computed, provide, ref } from 'vue'
import ExampleOverlays from '../ExampleOverlays.vue'
import { fixtureLogger } from './local-documents'

const props = defineProps<{ state: 'populated' | 'empty' | 'error' }>()
const node = (pathname: string, kind: 'file' | 'dir', children: TreeNode[] | null = null): TreeNode => ({
  entry: { pathname, kind },
  children,
  expanded: kind === 'dir',
})
const tree = ref<TreeNode[]>(
  props.state === 'empty'
    ? []
    : [
        node('Документы', 'dir', [node('Документы/План.arx', 'file'), node('Документы/Заметка.md', 'file')]),
        node('Материалы', 'dir', [node('Материалы/Пейзаж.png', 'file'), { ...node('Материалы/Архив.pdf', 'file'), pending: true }]),
        node('README.md', 'file'),
      ],
)
const selectedPath = ref<string | null>(null)
const renamingPath = ref<string | null>(null)
const opened = ref('')
const find = (path: string, nodes = tree.value): TreeNode | undefined => {
  for (const entry of nodes) {
    if (entry.entry.pathname === path) return entry
    const child = find(path, entry.children ?? [])
    if (child) return child
  }
}
const expanded = computed(() => {
  const paths: string[] = []
  const walk = (nodes: TreeNode[]) =>
    nodes.forEach((entry) => {
      if (entry.expanded) paths.push(entry.entry.pathname)
      walk(entry.children ?? [])
    })
  walk(tree.value)
  return paths
})
const children = (parent: string) => (parent ? (find(parent)?.children ?? tree.value) : tree.value)
function add(parent: string, name: string, kind: 'file' | 'dir') {
  const path = `${parent ? `${parent}/` : ''}${name}`
  if (find(path)) throw new Error('Имя уже занято в локальном примере.')
  children(parent).push(node(path, kind, kind === 'dir' ? [] : null))
  return path
}
const explorer: ExplorerUiServices['explorer'] = {
  root: '',
  tree,
  selectedPath,
  renamingPath,
  fileTemplates: ref<FileTemplate[]>([]),
  displayName: (entry) => ({ text: entry.entry.pathname.split('/').pop() ?? '', hiddenExtension: '', fullName: (value) => value }),
  iconFor: () => undefined,
  expandedPaths: () => expanded.value,
  canMoveEntry: (from, target) => target !== from && !target.startsWith(`${from}/`),
  async moveEntry(from, to) {
    const entry = find(from)
    if (!entry) throw new Error('Missing local entry')
    await this.deleteEntry(from)
    entry.entry = { ...entry.entry, pathname: to }
    children(to.includes('/') ? to.slice(0, to.lastIndexOf('/')) : '').push(entry)
  },
  async expand(entry) {
    entry.expanded = true
  },
  collapse: (entry) => {
    entry.expanded = false
  },
  collapseAll() {
    const walk = (nodes: TreeNode[]) =>
      nodes.forEach((entry) => {
        entry.expanded = false
        walk(entry.children ?? [])
      })
    walk(tree.value)
  },
  async loadRoot() {
    if (props.state === 'error') throw new Error('Не удалось прочитать локальный список файлов.')
  },
  async restoreExpanded(paths) {
    for (const path of paths) {
      const entry = find(path)
      if (entry) entry.expanded = true
    }
  },
  async reveal(path) {
    selectedPath.value = path
  },
  async renameEntry(path, name) {
    const entry = find(path)
    if (entry) entry.entry = { ...entry.entry, pathname: `${path.includes('/') ? path.slice(0, path.lastIndexOf('/') + 1) : ''}${name}` }
  },
  async createFile(parent, name) {
    return add(parent, name, 'file')
  },
  async createDir(parent, name) {
    return add(parent, name, 'dir')
  },
  async deleteEntry(path) {
    const parent = path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : ''
    const entries = children(parent)
    const index = entries.findIndex((entry) => entry.entry.pathname === path)
    if (index >= 0) entries.splice(index, 1)
  },
  getContributedActions: () => [],
  async importFiles(parent, sources) {
    return sources.map((source) => ({ name: source.name, path: add(parent, source.name, 'file') }))
  },
}
provide(ExplorerUiKey, {
  explorer,
  logger: fixtureLogger,
  open: async (path) => {
    opened.value = path
  },
  expanded: () => [],
  saveExpanded() {},
  activePath: () => null,
})
</script>

<template>
  <div class="explorer-example">
    <FileTreeView />
    <p v-if="opened" role="status">{{ opened }}</p>
    <ExampleOverlays />
  </div>
</template>
<style scoped>
.explorer-example {
  height: 100%;
  display: flex;
  flex-direction: column;
}
.explorer-example :deep(.file-tree-wrap) {
  flex: 1;
  min-height: 0;
}
</style>
