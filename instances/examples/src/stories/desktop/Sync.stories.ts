import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import SyncExample from '../../sync/SyncExample.vue'

const meta = {
  id: 'plugin-sync-desktop',
  title: 'Desktop/Плагины/Синхронизация',
  tags: ['plugin:sync'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Synced: Story = {
  name: 'Синхронизировано',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="desktop"><SyncExample state="idle" /></ExampleFrame>',
  }),
}

export const Syncing: Story = {
  name: 'Синхронизация',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="desktop"><SyncExample state="syncing" /></ExampleFrame>',
  }),
}

export const Failure: Story = {
  name: 'Ошибка синхронизации',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="desktop"><SyncExample state="error" /></ExampleFrame>',
  }),
}

export const Download: Story = {
  name: 'Первое скачивание',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="desktop"><SyncExample state="download" /></ExampleFrame>',
  }),
}

export const DownloadFailed: Story = {
  name: 'Скачивание прервано',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="desktop"><SyncExample state="download-failed" /></ExampleFrame>',
  }),
}

export const DownloadDone: Story = {
  name: 'Скачивание завершено',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="desktop"><SyncExample state="download-done" /></ExampleFrame>',
  }),
}
