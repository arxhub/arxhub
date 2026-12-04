import '@arxhub/theme-preset'
import '@arxhub/theme'
import { provideShellFrame, type ShellFrame } from '@arxhub/uikit/hooks'
import { createApp, defineComponent, h } from 'vue'
import BudgetPrototype from './BudgetPrototype.vue'

const query = new URLSearchParams(location.search)
const frame: ShellFrame = query.get('frame') === 'mobile' ? 'mobile' : 'desktop'
const dark = query.get('theme') === 'dark'
document.documentElement.dataset.theme = dark ? 'dark' : 'light'
document.documentElement.classList.toggle('dark', dark)
document.documentElement.dataset.arxhubTheme = dark ? 'default-dark' : 'default'
const root = defineComponent({
  setup() {
    provideShellFrame(frame)
    return () => h(BudgetPrototype, { empty: query.get('fixture') === 'empty' })
  },
})
createApp(root).mount('#app')
