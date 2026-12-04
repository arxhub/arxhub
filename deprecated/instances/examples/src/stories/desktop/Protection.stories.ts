import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import ProtectionExample from '../../protection/ProtectionExample.vue'

const meta = {
  id: 'plugin-protection-desktop',
  title: 'Desktop/Плагины/Защита',
  tags: ['plugin:protection'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Settings: Story = {
  name: 'Безопасность',
  render: () => ({
    components: { ExampleFrame, ProtectionExample },
    template: '<ExampleFrame frame="desktop"><ProtectionExample state="settings" /></ExampleFrame>',
  }),
}

export const Entry: Story = {
  name: 'Первый запуск',
  render: () => ({
    components: { ExampleFrame, ProtectionExample },
    template: '<ExampleFrame frame="desktop"><ProtectionExample state="entry" /></ExampleFrame>',
  }),
}

export const Join: Story = {
  name: 'Подключение хранилища',
  render: () => ({
    components: { ExampleFrame, ProtectionExample },
    template: '<ExampleFrame frame="desktop"><ProtectionExample state="join" /></ExampleFrame>',
  }),
}

export const Phrase: Story = {
  name: 'Фраза после ввода кода',
  render: () => ({
    components: { ExampleFrame, ProtectionExample },
    template: '<ExampleFrame frame="desktop"><ProtectionExample state="phrase" /></ExampleFrame>',
  }),
}

export const ChangeCode: Story = {
  name: 'Смена кода',
  render: () => ({
    components: { ExampleFrame, ProtectionExample },
    template: '<ExampleFrame frame="desktop"><ProtectionExample state="change-code" /></ExampleFrame>',
  }),
}

export const Pairing: Story = {
  name: 'Подключение устройства',
  render: () => ({
    components: { ExampleFrame, ProtectionExample },
    template: '<ExampleFrame frame="desktop"><ProtectionExample state="pairing" /></ExampleFrame>',
  }),
}

export const Compare: Story = {
  name: 'Сравнение кодов',
  render: () => ({
    components: { ExampleFrame, ProtectionExample },
    template: '<ExampleFrame frame="desktop"><ProtectionExample state="pair-compare" /></ExampleFrame>',
  }),
}

export const Expired: Story = {
  name: 'Приглашение истекло',
  render: () => ({
    components: { ExampleFrame, ProtectionExample },
    template: '<ExampleFrame frame="desktop"><ProtectionExample state="pair-expired" /></ExampleFrame>',
  }),
}
