import type { Meta, StoryObj } from '@storybook/vue3-vite'
import ExampleFrame from '../../ExampleFrame.vue'
import KeystoreExample from '../../keystore/KeystoreExample.vue'

const meta = {
  id: 'plugin-keystore-mobile',
  title: 'Mobile/Плагины/Код устройства',
  tags: ['plugin:keystore'],
  parameters: { controls: { disable: true } },
} satisfies Meta
export default meta
type Story = StoryObj<typeof meta>

export const Unlock: Story = {
  name: 'Разблокировка',
  render: () => ({
    components: { ExampleFrame, KeystoreExample },
    template: '<ExampleFrame frame="mobile"><KeystoreExample state="unlock" /></ExampleFrame>',
  }),
}

export const Setup: Story = {
  name: 'Создание кода',
  render: () => ({
    components: { ExampleFrame, KeystoreExample },
    template: '<ExampleFrame frame="mobile"><KeystoreExample state="setup" /></ExampleFrame>',
  }),
}

export const Legacy: Story = {
  name: 'Прежний код',
  render: () => ({
    components: { ExampleFrame, KeystoreExample },
    template: '<ExampleFrame frame="mobile"><KeystoreExample state="legacy" /></ExampleFrame>',
  }),
}

export const Forgot: Story = {
  name: 'Код забыт',
  render: () => ({
    components: { ExampleFrame, KeystoreExample },
    template: '<ExampleFrame frame="mobile"><KeystoreExample state="forgot" /></ExampleFrame>',
  }),
}
