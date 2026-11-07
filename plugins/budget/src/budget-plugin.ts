import { Plugin, type PluginArgs, type PluginContext } from '@arxhub/core'
import { RepositoryExtension } from '@arxhub/plugin-repository'
import { ShellExtension } from '@arxhub/plugin-shell'
import { PluginVfs } from '@arxhub/vfs'
import { markRaw, watch } from 'vue'
import { BudgetExtension } from './budget-extension'
import { type BudgetCapture, browserBudgetCapture } from './capture-media'
import { BUDGET_TYPE_ID } from './contributions'
import { t } from './i18n/messages'
import { manifest } from './manifest'
import { mergeBudgets } from './merge'
import { ReceiptPhotoStore } from './receipt-photo-store'
import { BudgetStore } from './store'
import BudgetMonthsSheet from './ui/BudgetMonthsSheetHost.vue'
import BudgetNav from './ui/BudgetNavHost.vue'
import BudgetPage from './ui/BudgetPageHost.vue'
import { budgetBar, budgetSummary } from './ui/budget-view'

export interface BudgetPluginArgs extends PluginArgs {
  capture?: BudgetCapture
}

const budgetMetadata = (path: string): boolean => path === 'budget.jsonl' || /^conflict-[0-9a-f]{8}-budget(?:-\d+)?\.jsonl$/.test(path)

export class BudgetPlugin extends Plugin {
  private bringUp: Promise<void> | null = null
  private unwatch: (() => void) | null = null
  private unregisterMerger: (() => void) | null = null
  private readonly capture: BudgetCapture

  constructor(args: BudgetPluginArgs) {
    super(args, manifest)
    this.capture = args.capture ?? browserBudgetCapture
  }

  override create(ctx: PluginContext): void {
    super.create(ctx)
    ctx.extensions.register(BudgetExtension, () => ({
      store: new BudgetStore(ctx.services.get(PluginVfs).storage),
      // A pending file is absent locally, not an empty budget. Fetch it before either read or write.
      prepare: () => ctx.extensions.get(RepositoryExtension).materializeStorageIfPending(manifest.name, budgetMetadata),
      mutate: (work) => ctx.extensions.get(RepositoryExtension).mutateStorage(manifest.name, work, budgetMetadata),
      preparePhoto: (path) =>
        ctx.extensions.get(RepositoryExtension).materializeStorageIfPending(manifest.name, (candidate) => candidate === path),
      photos: new ReceiptPhotoStore(ctx.services.get(PluginVfs).storage),
      capture: this.capture,
    }))
  }

  override configure(ctx: PluginContext): void {
    super.configure(ctx)
    const repository = ctx.extensions.get(RepositoryExtension)
    const budget = ctx.extensions.get(BudgetExtension)
    ctx.extensions.get(ShellExtension).types.register({
      id: BUDGET_TYPE_ID,
      title: () => t('type.title'),
      icon: 'lu:wallet',
      order: 30,
      pinned: false,
      content: markRaw(BudgetPage),
      nav: { component: markRaw(BudgetNav), title: () => t('screen.sections') },
      bar: () => budgetBar(budget, this.logger),
      summary: () => budgetSummary(budget),
      sheet: { title: () => t('type.months'), content: markRaw(BudgetMonthsSheet) },
    })
    this.unwatch = watch(repository.storageRevision, () => {
      void budget.refresh().catch((error) => this.logger.error('Could not reload the budget after sync', error))
    })
    this.unregisterMerger = repository.registerContentMerger({
      id: 'budget',
      matches: (path) => path === 'storage/budget/budget.jsonl',
      merge: async (_path, base, local, remote) => {
        const merged = mergeBudgets(base, local, remote)
        return merged ? { merged, conflicts: 0 } : null
      },
    })
  }

  override start(ctx: PluginContext): Promise<void> {
    this.bringUp = ctx.extensions.get(BudgetExtension).refresh()
    void this.bringUp.catch((error) => this.logger.error('Could not open the budget', error))
    return super.start(ctx)
  }

  override async stop(ctx: PluginContext): Promise<void> {
    this.unwatch?.()
    this.unwatch = null
    this.unregisterMerger?.()
    this.unregisterMerger = null
    await this.bringUp?.catch(() => {})
    await ctx.extensions.get(BudgetExtension).stop()
    await super.stop(ctx)
  }
}
