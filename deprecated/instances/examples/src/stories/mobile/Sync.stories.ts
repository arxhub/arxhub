import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import SyncExample from '../../sync/SyncExample.vue'

const meta = {
  id: 'plugin-sync-mobile',
  title: 'Mobile/Плагины/Синхронизация',
  tags: ['plugin:sync'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Synced: Story = {
  name: 'Синхронизировано',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="mobile"><SyncExample state="idle" /></ExampleFrame>',
  }),
}

export const Syncing: Story = {
  name: 'Синхронизация',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="mobile"><SyncExample state="syncing" /></ExampleFrame>',
  }),
}

export const Failure: Story = {
  name: 'Ошибка синхронизации',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="mobile"><SyncExample state="error" /></ExampleFrame>',
  }),
}

export const Download: Story = {
  name: 'Первое скачивание',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="mobile"><SyncExample state="download" /></ExampleFrame>',
  }),
}

export const DownloadFailed: Story = {
  name: 'Скачивание прервано',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="mobile"><SyncExample state="download-failed" /></ExampleFrame>',
  }),
}

export const DownloadDone: Story = {
  name: 'Скачивание завершено',
  render: () => ({
    components: { ExampleFrame, SyncExample },
    template: '<ExampleFrame frame="mobile"><SyncExample state="download-done" /></ExampleFrame>',
  }),
}
