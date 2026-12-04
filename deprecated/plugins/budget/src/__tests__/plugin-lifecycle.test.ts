import { ExtensionContainer, type PluginContext } from '@arxhub/core'
import type { Logger } from '@arxhub/logger'
import { RepositoryExtension } from '@arxhub/plugin-repository'
import { ShellExtension } from '@arxhub/plugin-shell'
import { PluginVfs, type VirtualFileSystem } from '@arxhub/vfs'
import { describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { BudgetExtension } from '../budget-extension'
import { BudgetPlugin } from '../budget-plugin'
import { type BudgetData, emptyBudget } from '../model'
import type { BudgetStore } from '../store'
import { budgetBar } from '../ui/budget-view'

function silentLogger(): Logger {
  const logger: Logger = {
    debug: () => undefined,
    info: () => undefined,
    warn: () => undefined,
    error: () => undefined,
    child: () => logger,
  }
  return logger
}

function gatedLoad(): { store: BudgetStore; reached: Promise<void>; release(): void } {
  let reached: (() => void) | null = null
  let release: (() => void) | null = null
  const reachedPromise = new Promise<void>((resolve) => {
    reached = resolve
  })
  const wait = new Promise<void>((resolve) => {
    release = resolve
  })
  const store = {
    load: async (): Promise<BudgetData> => {
      reached?.()
      reached = null
      await wait
      return emptyBudget()
    },
  } as unknown as BudgetStore
  return { store, reached: reachedPromise, release: () => release?.() }
}

function build(): { ctx: PluginContext; plugin: BudgetPlugin; budget: BudgetExtension } {
  const logger = silentLogger()
  const extensions = new ExtensionContainer({ logger })
  // BudgetStore is replaced with a deterministic gated double below. PluginVfs still has to be
  // resolvable when the extension factory constructs the original store.
  const pluginVfs = new PluginVfs({} as VirtualFileSystem, 'budget')
  const ctx = {
    extensions,
    events: {},
    services: { get: () => pluginVfs },
  } as unknown as PluginContext
  const plugin = new BudgetPlugin({ logger })
  plugin.create(ctx)
  return { ctx, plugin, budget: extensions.get(BudgetExtension) }
}

describe('BudgetPlugin lifecycle', () => {
  it('reloads the displayed budget when repository storage changes', async () => {
    const { ctx, plugin, budget } = build()
    const repository = { storageRevision: ref(0), registerContentMerger: () => () => undefined }
    const updated = {
      ...emptyBudget(),
      accounts: [
        { id: 'cash', name: 'Cash', currency: 'RUB', openingBalance: 100, icon: 'lu:wallet', tone: 'cyan', order: 0, includeInBalance: true },
      ],
    }
    const load = vi.fn().mockResolvedValueOnce(emptyBudget()).mockResolvedValue(updated)
    const internals = budget as unknown as { store: BudgetStore; prepare: () => Promise<void> }
    internals.store = { load } as unknown as BudgetStore
    internals.prepare = () => Promise.resolve()
    const configured = {
      ...ctx,
      extensions: {
        get: (token: unknown) => {
          if (token === ShellExtension) return { types: { register: () => undefined } }
          if (token === RepositoryExtension) return repository
          if (token === BudgetExtension) return budget
          throw new Error('Unexpected extension')
        },
      },
    } as unknown as PluginContext
    plugin.configure(configured)
    try {
      await plugin.start(ctx)
      await (plugin as unknown as { bringUp: Promise<void> }).bringUp
      expect(budgetBar(budget)).toMatchObject({ icon: 'lu:calendar' })
      expect(budgetBar(budget)?.actions).toBeUndefined()
      repository.storageRevision.value++
      await vi.waitFor(() => expect(budget.data.value.accounts[0]?.name).toBe('Cash'))
      expect(load).toHaveBeenCalledTimes(2)
    } finally {
      await plugin.stop(ctx)
    }
  })

  it('contributes manual accounting without receipt settings or a receipt lookup client', async () => {
    const { ctx, plugin, budget } = build()
    const repository = { storageRevision: ref(0), registerContentMerger: () => () => undefined }
    const configured = {
      ...ctx,
      extensions: {
        get: (token: unknown) => {
          if (token === ShellExtension) return { types: { register: () => undefined } }
          if (token === RepositoryExtension) return repository
          if (token === BudgetExtension) return budget
          throw new Error('Unexpected extension')
        },
      },
    } as unknown as PluginContext
    plugin.configure(configured)
    await expect(
      budget.lookupReceipt({ fn: '1234567890123456', fd: '42', fp: '777', issuedAt: '2026-09-19T12:34', total: 1000, operation: 1 }),
    ).rejects.toMatchObject({ body: { code: 'BudgetReceiptLookupUnavailable' } })
    await plugin.stop(ctx)
  })

  it('returns from start before the budget store has loaded', async () => {
    const { ctx, plugin, budget } = build()
    const gate = gatedLoad()
    const internals = budget as unknown as { store: BudgetStore; prepare: () => Promise<void> }
    internals.store = gate.store
    internals.prepare = () => Promise.resolve()

    let startSettled = false
    const started = plugin.start(ctx).then(() => {
      startSettled = true
    })

    try {
      await gate.reached
      await Promise.resolve()

      // ArxHub awaits start() before mounting the shell. The store may be remote, so its load must
      // remain detached and the first paint must be able to proceed while status is still opening.
      expect(startSettled).toBe(true)
      expect(budget.status.value).toBe('opening')

      gate.release()
      await started
      await (plugin as unknown as { bringUp: Promise<void> | null }).bringUp
      expect(budget.status.value).toBe('ready')
    } finally {
      gate.release()
      await plugin.stop(ctx).catch(() => undefined)
    }
  })
})
