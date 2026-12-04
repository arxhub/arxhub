import type { Locator, Page } from '@playwright/test'
import { activeTypeKey, expect, isMobileFrame, openNavigation, openType, SEEDED_MNEMONIC, SETTINGS_TYPE, test } from './fixtures'

import { signedPost } from './signed-request'

// These tests replace one budget file per stand; only the two separate frame stands may run in parallel.
test.describe.configure({ mode: 'default' })

const header = '{"type":"budget","version":1}\n'
const storage = 'storage/budget/budget.jsonl'
const receiptPhotoPng = Buffer.from(
  [
    'iVBORw0KGgoAAAANSUhEUgAAAUgAAAFIAQMAAAAI2vVwAAAABlBMVEUAAAD///+l2Z/dAAAAAnRSTlP//8i138cAAAAJcEhZcwAACxIAAAsS',
    'AdLdfvwAAAF+SURBVGiB7dXRbsUwCANQ//9PM63YhFTbBHevznalNpz2wUEUMV2wtLS0tHxL5Pq+wfMD96piuZKMljXy58G4keVMMndZRd4q',
    'lh/J/DH8sPyXVOaUYfmp5K6ihwbErzPE8i955sD7jxXLjdRS4Fm7SpYL+VQ4FELfruvCciMZee5xxuoANB0s55I7al/lnUgNbTmXqU9',
    'Fvdta2HIuK3+N2oo/92G5kjVkcwPnebwOwHIic6oqdo3YnAzAfUaWE8l5AB7CtRsRlivZC+0UOCl68pYTGZwMoQ7mlUphuZLK+DyJPA',
    'icl1huJJj0q6T3WK4k0842Rl0F6inLrYQGbaiR1cnROtlyIjUIrjbO+NXllgupNmb/1kyIi1hOJUdBtTH4JcvUW4tbjqQWJFvmfIflQ',
    'irjtqn460AsFzJzP/NBJ5G7lmsJ9S84GFBfLVydbLmRLWX+6xAsP5AZM68qdPyQvOXfUj7U0eeWVcuFVM7t5sn/PGu5kKNlaWlpadn',
    'XFy599ueCl7G7AAAAAElFTkSuQmCC',
  ].join(''),
  'base64',
)
// Both frames open the period picker from the journal.
async function showMonth(app: Page, month: string): Promise<void> {
  if (!(await isMobileFrame(app))) {
    const picker = app.getByRole('button', { name: 'Budget months' })
    await picker.click()
    await app.locator('[data-month]').first().waitFor()
    const option = app.locator(`[data-month="${month}"]`)
    if (await option.isVisible()) {
      await option.click()
    } else {
      await picker.click()
      const selected = await picker.getAttribute('data-period-month')
      if (!selected) throw new Error('Budget period has no selected month')
      const monthIndex = (value: string) => Number(value.slice(0, 4)) * 12 + Number(value.slice(5, 7))
      const delta = monthIndex(month) - monthIndex(selected)
      const arrow = app.getByRole('button', { name: delta < 0 ? 'Previous month' : 'Next month', exact: true })
      for (let i = 0; i < Math.abs(delta); i++) await arrow.click()
    }
    return
  }
  await app.locator('.period-trigger').click()
  const months = app.getByTestId('budget-months')
  await months.getByTestId(`budget-month:${month}`).click()
  await expect(months).toBeHidden()
}

const captureSeed = [
  { type: 'budget', version: 2 },
  { type: 'account', id: 'rub', name: 'Everyday', currency: 'RUB', openingBalance: 100_000 },
  { type: 'category', id: 'food', name: 'Food', kind: 'expense' },
  { type: 'place', id: 'store', name: 'Store', latitude: null, longitude: null },
]
  .map((entry) => JSON.stringify(entry))
  .join('\n')

async function section(app: Page, name: string): Promise<void> {
  if (await isMobileFrame(app)) await activeTypeKey(app).click()
  await app.getByRole('tree', { name: 'Budget sections' }).getByRole('treeitem', { name, exact: true }).click()
}
async function selectReport(app: Page, label: 'Totals' | 'Transactions'): Promise<void> {
  if (!(await isMobileFrame(app))) return
  if (label === 'Totals') await app.getByRole('button', { name: 'Totals', exact: true }).click()
  else await app.getByTestId('budget-page').getByRole('button', { name: 'Back', exact: true }).click()
}

async function newEntry(app: Page, amount: string, kind = 'Expense'): Promise<Locator> {
  await app.getByRole('button', { name: 'New transaction', exact: true }).click()
  const dialog = app.getByRole('dialog', { name: 'New transaction', exact: true })
  await dialog.getByLabel('Transaction type').getByText(kind, { exact: true }).click()
  if (kind === 'Expense') await dialog.getByRole('button', { name: 'No place', exact: true }).click()
  await dialog.getByLabel('Amount', { exact: true }).fill(amount)
  await dialog.getByRole('button', { name: 'Continue', exact: true }).click()
  if (kind !== 'Transfer') await dialog.getByRole('button', { name: 'Skip category', exact: true }).click()
  return dialog
}
async function details(dialog: Locator): Promise<void> {
  await dialog.getByRole('button', { name: 'Transaction details', exact: true }).click()
}
async function done(dialog: Locator): Promise<void> {
  await dialog.getByRole('button', { name: 'Done', exact: true }).click()
  await expect(dialog).toBeHidden()
}

test.describe('budget accounting', () => {
  test.describe.configure({ mode: 'serial' })

  test('manual release has no receipt lookup route or receipt settings', async ({ app }) => {
    const response = await signedPost(app, SEEDED_MNEMONIC, '/api/budget/receipt', {})
    expect(response.status()).toBe(404)
    await openType(app, 'Settings', SETTINGS_TYPE)
    await openNavigation(app)
    await expect(app.locator('.settings-nav')).toBeVisible()
    await expect(app.locator('.settings-nav')).not.toContainText('Budget receipts')
  })

  test('records income and uncategorized expenses, restores JSONL and edits safely', async ({ app, vault }) => {
    test.setTimeout(90_000)
    await vault.writeData(storage, header)
    await app.reload()
    await openType(app, 'Budget', 'arxhub.budget')
    await section(app, 'Accounts')
    await app.getByRole('button', { name: 'New account', exact: true }).click()
    let dialog = app.getByRole('dialog', { name: 'New account', exact: true })
    await dialog.getByLabel('Name', { exact: true }).fill('Everyday')
    await dialog.getByLabel('Currency', { exact: true }).fill('RUB')
    await dialog.getByLabel('Opening balance', { exact: true }).fill('1000')
    await dialog.getByRole('button', { name: 'Save account', exact: true }).click()
    await expect(dialog).toBeHidden()
    await section(app, 'Overview')
    for (const [kind, amount, title] of [
      ['Expense', '250,50', 'Lunch'],
      ['Income', '2000', 'Pay'],
    ]) {
      dialog = await newEntry(app, amount, kind)
      await dialog.getByLabel('Title (optional)', { exact: true }).fill(title)
      await details(dialog)
      await dialog.getByLabel('Date', { exact: true }).fill('2026-09-19')
      await dialog.getByRole('button', { name: 'Add', exact: true }).click()
      await expect(dialog).toBeHidden()
    }
    await showMonth(app, '2026-09')
    const summary = app.getByTestId('budget-summary')
    await selectReport(app, 'Totals')
    const report = (await isMobileFrame(app)) ? app.getByTestId('budget-totals') : summary
    await expect(report).toContainText('2,749.50')
    for (const amount of ['2,000.00', '250.50', '1,749.50']) await expect(report).toContainText(amount)
    const lines = (await vault.readData(storage))
      .trim()
      .split('\n')
      .map((line) => JSON.parse(line))
    expect(lines[0]).toEqual({ type: 'budget', version: 3 })
    expect(
      lines
        .filter((entry) => entry.type === 'transaction')
        .map((entry) => entry.amount)
        .sort((a, b) => a - b),
    ).toEqual([25050, 200000])
    expect(lines.filter((entry) => entry.type === 'transaction').every((entry) => entry.categoryId === null && entry.placeId === null)).toBe(
      true,
    )
    await app.reload()
    await openType(app, 'Budget', 'arxhub.budget')
    await showMonth(app, '2026-09')
    await app.getByTestId('budget-transactions').getByRole('button', { name: /Lunch/ }).click()
    dialog = app.getByRole('dialog', { name: 'Edit transaction', exact: true })
    await dialog.getByLabel('Title (optional)', { exact: true }).fill('Lunch corrected')
    await done(dialog)
    await expect(app.getByTestId('budget-transactions')).toContainText('Lunch corrected')
    await app.reload()
    await openType(app, 'Budget', 'arxhub.budget')
    await showMonth(app, '2026-09')
    await expect(app.getByTestId('budget-transactions')).toContainText('Lunch corrected')
    await app
      .getByTestId('budget-transactions')
      .getByRole('button', { name: /Lunch corrected/ })
      .click()
    await dialog.getByRole('button', { name: 'Delete', exact: true }).click()
    const confirm = app.getByRole('dialog', { name: 'Delete transaction?', exact: true })
    await confirm.getByRole('button', { name: 'Delete', exact: true }).click()
    await expect(dialog).toBeHidden()
    await expect(app.getByTestId('budget-transactions')).not.toContainText('Lunch corrected')
    await selectReport(app, 'Totals')
    await expect(report).toContainText('3,000.00')
  })

  test('manual photo and items work, and legacy fiscal details survive editing', async ({ app, vault }) => {
    test.setTimeout(90_000)
    const legacy = {
      type: 'transaction',
      id: 'legacy',
      accountId: 'rub',
      categoryId: 'food',
      kind: 'expense',
      amount: 1000,
      date: '2026-09-19',
      note: 'Corner market',
      placeId: null,
      items: [{ id: 'bread', name: 'Bread', quantity: '1', unitPrice: 1200, total: 1000 }],
      attachments: [],
      fiscalReceipt: { fn: '1234567890123456', fd: '123', fp: '456', issuedAt: '2026-09-19T12:34', total: 1000, operation: 1 },
    }
    await vault.writeData(storage, `${captureSeed}\n${JSON.stringify(legacy)}\n`)
    await app.reload()
    await openType(app, 'Budget', 'arxhub.budget')
    await showMonth(app, '2026-09')
    const legacyRow = app.getByTestId('budget-transactions').getByRole('button', { name: /Corner market/ })
    await expect(legacyRow).toBeVisible()
    if (await isMobileFrame(app)) await expect(legacyRow.locator('time')).toHaveCount(0)
    await legacyRow.click()
    let dialog = app.getByRole('dialog', { name: 'Edit transaction', exact: true })
    await details(dialog)
    await expect(dialog.getByRole('button', { name: 'Scan receipt QR from photo' })).toHaveCount(0)
    await expect(dialog.getByLabel('Import receipt JSON')).toHaveCount(0)
    await expect(dialog.getByRole('button', { name: 'Remove fiscal details' })).toBeVisible()
    await dialog.getByLabel('Note', { exact: true }).fill('Corner market edited')
    await done(dialog)
    let records = (await vault.readData(storage))
      .trim()
      .split('\n')
      .map((line) => JSON.parse(line))
    expect(records.find((entry) => entry.id === 'legacy')).toMatchObject({
      note: 'Corner market edited',
      items: legacy.items,
      fiscalReceipt: legacy.fiscalReceipt,
    })
    const receiptRequests: string[] = []
    app.on('request', (request) => {
      if (request.url().includes('/api/budget/receipt')) receiptRequests.push(request.url())
    })
    dialog = await newEntry(app, '10')
    await dialog.getByLabel('Title (optional)', { exact: true }).fill('Manual purchase')
    await details(dialog)
    await dialog.getByLabel('Date', { exact: true }).fill('2026-09-19')
    await dialog.getByLabel('Choose receipt photo').setInputFiles({ name: 'receipt-photo.png', mimeType: 'image/png', buffer: receiptPhotoPng })
    await expect(dialog).toContainText('receipt-photo.png')
    await dialog.getByRole('button', { name: 'Add item', exact: true }).click()
    await dialog.getByLabel('Item 1').getByLabel('Name').fill('Bread')
    await dialog.getByLabel('Item 1').getByLabel('Unit price').fill('10')
    await dialog.getByRole('button', { name: 'Add', exact: true }).click()
    await expect(dialog).toBeHidden()
    expect(receiptRequests).toEqual([])
    records = (await vault.readData(storage))
      .trim()
      .split('\n')
      .map((line) => JSON.parse(line))
    expect(records.find((entry) => entry.title === 'Manual purchase')).toMatchObject({
      amount: 1000,
      items: [{ name: 'Bread', quantity: '1', unitPrice: 1000, total: 1000 }],
      fiscalReceipt: null,
      attachments: [expect.objectContaining({ name: 'receipt-photo.png', mimeType: 'image/png' })],
    })
    await app.reload()
    await openType(app, 'Budget', 'arxhub.budget')
    await showMonth(app, '2026-09')
    await app
      .getByTestId('budget-transactions')
      .getByRole('button', { name: /Manual purchase/ })
      .click()
    dialog = app.getByRole('dialog', { name: 'Edit transaction', exact: true })
    await details(dialog)
    await dialog.getByRole('button', { name: 'View receipt-photo.png' }).click()
    await expect(app.locator('img.large-preview[alt="receipt-photo.png"]')).toBeVisible()
  })

  test('an unreadable budget remains intact and can be retried', async ({ app, vault }) => {
    const broken = `${header}{"type":"transaction"\n`
    await vault.writeData(storage, broken)
    await app.reload()
    await openType(app, 'Budget', 'arxhub.budget')
    const page = app.getByTestId('budget-page')
    await expect(page.getByRole('alert')).toContainText('line 2')
    expect(await vault.readData(storage)).toBe(broken)
    await expect(app.getByRole('button', { name: 'New transaction', exact: true })).toHaveCount(0)
    await vault.writeData(storage, header)
    await page.getByRole('button', { name: 'Retry', exact: true }).click()
    await expect(page.getByTestId('budget-summary')).toContainText('Create an account')
  })
})

test('opens the combined balance and switches to a single wallet', async ({ app, vault }) => {
  const mobile = await isMobileFrame(app)
  const savings = { type: 'account', id: 'savings', name: 'Savings', currency: 'RUB', openingBalance: 200000 }
  await vault.writeData(storage, `${captureSeed}\n${JSON.stringify(savings)}\n`)
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  if (mobile) await selectReport(app, 'Totals')
  const card = app.getByTestId('budget-current-balance')
  await expect(card.getByRole('heading')).toHaveText('Total balance')
  await expect(card.locator('strong')).toContainText(/3,000/)
  if (mobile) await app.getByRole('button', { name: 'Back', exact: true }).click()
  await (mobile ? app.getByTestId('object-bar-parts') : app.getByRole('button', { name: 'Wallet: All wallets' })).click()
  const account = mobile ? app.getByRole('dialog').getByRole('button', { name: /Everyday/ }) : app.getByRole('menuitem', { name: /Everyday/ })
  await account.click()
  if (mobile) await selectReport(app, 'Totals')
  await expect(card.getByRole('heading')).toHaveText('Wallet balance')
  await expect(card.locator('strong')).toContainText(/1,000/)
})

test('mobile mixed currencies open one report and drill into a wallet without quotes', async ({ app, vault }) => {
  test.skip(!(await isMobileFrame(app)), 'mobile wallet report')
  const usd = { type: 'account', id: 'usd', name: 'Travel', currency: 'USD', openingBalance: 10000 }
  const purchase = {
    type: 'transaction',
    id: 'local',
    accountId: 'rub',
    categoryId: 'food',
    kind: 'expense',
    amount: 100,
    date: '2026-09-01',
    note: 'Lunch',
    placeId: null,
    items: [],
    attachments: [],
    fiscalReceipt: null,
  }
  const abroad = { ...purchase, id: 'abroad', accountId: 'usd', amount: 1250 }
  await vault.writeData(storage, [captureSeed, ...[usd, purchase, abroad].map((entry) => JSON.stringify(entry))].join('\n') + '\n')
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  await showMonth(app, '2026-09')
  await section(app, 'Totals')
  const report = app.getByTestId('budget-totals')
  await expect(report.getByRole('heading', { name: 'By transaction count' })).toBeVisible()
  await expect(report.getByRole('button', { name: /^Expenses/ })).toContainText('2 transactions')
  await app.getByTestId('object-bar-parts').click()
  await app
    .getByRole('dialog')
    .getByRole('button', { name: /Travel/ })
    .click()
  await openType(app, 'Documents')
  await openType(app, 'Budget', 'arxhub.budget')
  await expect(app.getByTestId('object-bar-parts')).toContainText('Travel')
  await expect(report.getByRole('button', { name: /^Expenses/ })).toContainText('12.50')
  await report.getByRole('button', { name: /Food/ }).click()
  await expect(app.locator('[data-transaction-id]')).toHaveCount(1)
  await expect(app.locator('[data-transaction-id="abroad"]')).toBeVisible()
  await app.goBack()
  await app.goBack()
  await expect(app.getByTestId('object-bar-parts')).toContainText('All wallets')
  await expect(report.getByRole('heading', { name: 'By transaction count' })).toBeVisible()
})

test('integrated review and entry preserve context, keyboard and money', async ({ app, vault }, info) => {
  test.setTimeout(90_000)
  const now = new Date()
  const month = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`
  const date = `${month}-02`
  await vault.writeData(
    storage,
    `${captureSeed}\n${JSON.stringify({ type: 'transaction', id: 'old', accountId: 'rub', categoryId: 'food', kind: 'expense', amount: 12550, date, note: 'Groceries', placeId: null, items: [], attachments: [], fiscalReceipt: null })}\n`,
  )
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  const summary = app.getByTestId('budget-summary')
  await selectReport(app, 'Totals')
  const report = (await isMobileFrame(app)) ? app.getByTestId('budget-totals') : summary
  await expect(report).toContainText('125.50')
  await report.getByRole('button', { name: /Expenses/ }).click()
  await expect(app.getByRole('heading', { name: 'Expense statistics' })).toBeVisible()
  await summary.getByRole('button', { name: /Food/ }).click()
  await expect(app.getByTestId('budget-transactions')).toContainText('Groceries')
  await expect(app.getByTestId('budget-page').getByRole('button', { name: 'Budget months' })).toHaveCount((await isMobileFrame(app)) ? 0 : 1)
  await app.getByTestId('budget-page').getByRole('button', { name: 'Back', exact: true }).click()
  await expect(app.getByRole('heading', { name: 'Expense statistics' })).toBeVisible()
  await app.getByTestId('budget-page').getByRole('button', { name: 'Back', exact: true }).click()
  await selectReport(app, 'Transactions')
  const journal = app.getByTestId('budget-transactions')
  const query = app.getByRole('textbox', { name: 'Search transactions' })
  if (await isMobileFrame(app)) await app.getByRole('button', { name: 'Search transactions' }).click()
  await query.fill('grocery-no-match')
  await expect(journal.getByText('No matching transactions')).toBeVisible()
  await query.fill('groc')
  await journal.getByRole('button', { name: 'Filters', exact: true }).click()
  const filterDialog = app.getByRole('dialog', { name: 'Filters', exact: true })
  await filterDialog.getByText('Expense', { exact: true }).click()
  await filterDialog.getByRole('button', { name: 'Apply', exact: true }).click()
  await expect(journal.locator('[data-transaction-id]')).toHaveText(/Groceries/)
  await journal.getByRole('button', { name: 'Reset', exact: true }).click()
  await expect(query).toHaveValue('')
  if (await isMobileFrame(app)) await app.getByRole('button', { name: 'Back', exact: true }).click()
  const artifact = `../issue-board/evidence/budget-integrated/${info.project.name}`
  await app.screenshot({ path: `${artifact}-overview-light.png` })
  await app.getByRole('button', { name: 'New transaction', exact: true }).click()
  const dialog = app.getByRole('dialog', { name: 'New transaction', exact: true })
  await dialog.getByRole('button', { name: 'No place', exact: true }).click()
  await expect(dialog.getByLabel('Amount', { exact: true })).toBeVisible()
  if (await isMobileFrame(app)) {
    await expect(dialog.getByLabel('Amount', { exact: true })).toHaveAttribute('inputmode', 'none')
    for (const digit of ['1', '2', '5']) await dialog.getByRole('button', { name: digit, exact: true }).click()
    await expect(dialog.getByLabel('Amount', { exact: true })).toHaveValue('125')
  } else {
    await dialog.getByLabel('Amount', { exact: true }).fill('125')
  }
  await app.screenshot({ path: `${artifact}-amount-light.png` })
  await dialog.getByRole('button', { name: 'Calculator', exact: true }).click()
  await dialog.getByLabel('Calculator', { exact: true }).fill('0.1+0.2')
  await dialog.getByRole('button', { name: '=', exact: true }).click()
  await dialog.getByRole('button', { name: 'Use result', exact: true }).click()
  await expect(dialog.getByLabel('Amount', { exact: true })).toHaveValue('0.30')
  await dialog.getByRole('button', { name: 'Continue', exact: true }).click()
  await dialog.getByRole('button', { name: 'Skip category', exact: true }).click()
  await dialog.getByLabel('Title (optional)', { exact: true }).fill('Exact decimal')
  if (await isMobileFrame(app)) {
    await app.evaluate(() => history.back())
    await expect(dialog.getByRole('button', { name: 'Skip category', exact: true })).toBeVisible()
    await dialog.getByRole('button', { name: 'Skip category', exact: true }).click()
    await expect(dialog.getByLabel('Title (optional)', { exact: true })).toHaveValue('Exact decimal')
  }
  await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(dialog).toBeHidden()
  const records = (await vault.readData(storage))
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
  expect(records.find((entry) => entry.title === 'Exact decimal')).toMatchObject({ amount: 30, categoryId: null, placeId: null })
  await expect(app.getByTestId('budget-transactions')).toContainText('Exact decimal')
  await app.evaluate(() => {
    document.documentElement.setAttribute('data-theme', 'dark')
    document.documentElement.style.colorScheme = 'dark'
  })
  await app.screenshot({ path: `${artifact}-overview-dark.png` })
  if (!(await isMobileFrame(app))) {
    await app.setViewportSize({ width: 640, height: 800 })
    await expect(app.getByTestId('budget-page')).toBeVisible()
    expect(await app.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
    await app.screenshot({ path: `${artifact}-overview-narrow-dark.png` })
  }
})

test('cancel restores an unconfirmed amount and fiscal unlink requires confirmation', async ({ app, vault }) => {
  const legacy = {
    type: 'transaction',
    id: 'receipt',
    accountId: 'rub',
    categoryId: 'food',
    kind: 'expense',
    amount: 1000,
    date: '2026-09-19',
    note: 'Protected receipt',
    placeId: null,
    items: [],
    attachments: [],
    fiscalReceipt: { fn: '1234567890123456', fd: '123', fp: '456', issuedAt: '2026-09-19T12:34', total: 1000, operation: 1 },
  }
  await vault.writeData(storage, `${captureSeed}\n${JSON.stringify(legacy)}\n`)
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  await showMonth(app, '2026-09')
  await app
    .getByTestId('budget-transactions')
    .getByRole('button', { name: /Protected receipt/ })
    .click()
  const dialog = app.getByRole('dialog', { name: 'Edit transaction', exact: true })
  await dialog.getByRole('button', { name: /10.00/ }).click()
  if (await isMobileFrame(app)) {
    await dialog.getByRole('button', { name: '2', exact: true }).click()
    await expect(dialog.getByLabel('Amount', { exact: true })).toHaveValue('2')
    await app.goBack()
    await expect(dialog.getByRole('button', { name: /10.00/ })).toBeVisible()
    await dialog.getByRole('button', { name: 'Back', exact: true }).click()
  } else {
    await dialog.getByLabel('Amount', { exact: true }).fill('2')
    await dialog.getByRole('button', { name: 'Cancel', exact: true }).click()
  }
  await expect(dialog).toBeHidden()
  let records = (await vault.readData(storage))
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
  expect(records.find((entry) => entry.id === 'receipt').amount).toBe(1000)
  await app
    .getByTestId('budget-transactions')
    .getByRole('button', { name: /Protected receipt/ })
    .click()
  await details(dialog)
  await dialog.getByRole('button', { name: 'Remove fiscal details', exact: true }).click()
  const confirm = app.getByRole('dialog', { name: 'Remove fiscal details', exact: true })
  await expect(confirm).toBeVisible()
  await confirm.getByRole('button', { name: 'Cancel', exact: true }).click()
  await done(dialog)
  records = (await vault.readData(storage))
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
  expect(records.find((entry) => entry.id === 'receipt').fiscalReceipt).toEqual(legacy.fiscalReceipt)
})

test('discard after a conflicting autosave cannot write a hidden draft', async ({ app, vault }) => {
  const legacy = {
    type: 'transaction',
    id: 'conflict',
    accountId: 'rub',
    categoryId: 'food',
    kind: 'expense',
    amount: 1000,
    date: '2026-09-19',
    note: 'Concurrent purchase',
    placeId: null,
    items: [],
    attachments: [],
    fiscalReceipt: null,
  }
  await vault.writeData(storage, `${captureSeed}\n${JSON.stringify(legacy)}\n`)
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  await showMonth(app, '2026-09')
  await app
    .getByTestId('budget-transactions')
    .getByRole('button', { name: /Concurrent purchase/ })
    .click()
  const dialog = app.getByRole('dialog', { name: 'Edit transaction', exact: true })
  await vault.writeData(storage, `${captureSeed}\n${JSON.stringify({ ...legacy, note: 'Remote purchase' })}\n`)
  await dialog.getByLabel('Title (optional)', { exact: true }).fill('Local edit')
  await expect(dialog.getByRole('alert')).toContainText('changed elsewhere')
  await dialog.getByLabel('Title (optional)', { exact: true }).fill('Discard me')
  await dialog.getByRole('button', { name: 'Discard unsaved changes', exact: true }).click()
  await expect(dialog).toBeHidden()
  // Wait past the editor debounce to detect a hidden write after dismissal.
  await app.waitForTimeout(650)
  const records = (await vault.readData(storage))
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
  expect(records.find((entry) => entry.id === 'conflict')).toMatchObject({ note: 'Remote purchase' })
  expect(records.find((entry) => entry.id === 'conflict').title).not.toBe('Discard me')
})

test('transfer stays out of spending and an edited transaction can be duplicated', async ({ app, vault }) => {
  const seed = `${captureSeed}\n${JSON.stringify({ type: 'account', id: 'savings', name: 'Savings', currency: 'RUB', openingBalance: 0 })}\n`
  await vault.writeData(storage, seed)
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  let dialog = await newEntry(app, '100', 'Transfer')
  await dialog
    .getByRole('group', { name: 'To account', exact: true })
    .getByRole('button', { name: /Choose account/ })
    .click()
  if (await isMobileFrame(app)) {
    const picker = app.getByRole('dialog', { name: 'To account', exact: true })
    await picker.getByRole('button', { name: 'Savings', exact: true }).click()
    await expect(picker).toBeHidden()
  } else await app.getByRole('menuitem', { name: 'Savings', exact: true }).click()
  await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(dialog).toBeHidden()
  let records = (await vault.readData(storage))
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
  expect(records.filter((entry) => entry.type === 'transaction')).toMatchObject([
    { kind: 'transfer', accountId: 'rub', toAccountId: 'savings', amount: 10000 },
  ])
  await selectReport(app, 'Totals')
  const report = (await isMobileFrame(app)) ? app.getByTestId('budget-totals') : app.getByTestId('budget-summary')
  await expect(report.getByRole('button', { name: /Expenses/ })).toContainText('0.00')
  await selectReport(app, 'Transactions')
  await app
    .getByTestId('budget-transactions')
    .getByRole('button', { name: /Transfer/ })
    .click()
  dialog = app.getByRole('dialog', { name: 'Edit transaction', exact: true })
  await dialog.getByRole('button', { name: 'Duplicate', exact: true }).click()
  await expect(dialog).toBeHidden()
  records = (await vault.readData(storage))
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
  const transactions = records.filter((entry) => entry.type === 'transaction')
  expect(transactions).toHaveLength(2)
  expect(transactions[0].id).not.toBe(transactions[1].id)
  expect(transactions.every((entry) => entry.kind === 'transfer' && entry.amount === 10000)).toBe(true)
})

test('place-first remembers a new place category for the next purchase', async ({ app, vault }, info) => {
  await app.context().grantPermissions(['geolocation'])
  await app.context().setGeolocation({ latitude: 54.71, longitude: 20.45, accuracy: 10 })
  await vault.writeData(storage, `${captureSeed}\n`)
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  await app.getByRole('button', { name: 'New transaction', exact: true }).click()
  let dialog = app.getByRole('dialog', { name: 'New transaction', exact: true })
  await expect(dialog.getByText('Where did you buy it?', { exact: true })).toBeVisible()
  await dialog.getByRole('button', { name: 'Add place', exact: true }).click()
  await dialog.getByLabel('New place name', { exact: true }).fill('Corner shop')
  await expect(dialog.getByText('Locating…', { exact: true })).toBeHidden()
  await dialog.getByRole('button', { name: 'Save place', exact: true }).click()
  await expect(dialog.getByText('Category for Corner shop', { exact: true })).toBeVisible()
  await dialog.getByRole('button', { name: 'Food', exact: true }).click()
  await dialog.getByLabel('Amount', { exact: true }).fill('19.50')
  await dialog.getByRole('button', { name: 'Continue', exact: true }).click()
  await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(dialog).toBeHidden()
  await app.reload()
  await app.getByRole('button', { name: 'New transaction', exact: true }).click()
  dialog = app.getByRole('dialog', { name: 'New transaction', exact: true })
  const mobile = await isMobileFrame(app)
  const suggestion = dialog.getByRole('button', { name: mobile ? 'Corner shop Nearby' : 'Recognized Corner shop nearby.', exact: true })
  await expect(suggestion).toBeVisible()
  if (mobile) {
    const shops = dialog.getByRole('button', { name: /Corner shop|^Store$/ })
    await expect(shops).toHaveCount(2)
    await expect(shops.first()).toHaveAccessibleName('Corner shop Nearby')
  }
  await app.screenshot({ path: `../issue-board/evidence/budget-integrated/${info.project.name}-place-first.png` })
  await expect(dialog.getByLabel('Amount', { exact: true })).toBeHidden()
  await suggestion.click()
  await expect(dialog.getByLabel('Amount', { exact: true })).toBeVisible()
  await expect(dialog.getByRole('button', { name: /Corner shop.*Food/ })).toBeVisible()
  await dialog.getByLabel('Amount', { exact: true }).fill('10')
  await dialog.getByRole('button', { name: 'Continue', exact: true }).click()
  await expect(dialog.getByLabel('Title (optional)', { exact: true })).toBeVisible()
  await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(dialog).toBeHidden()
  const rows = (await vault.readData(storage))
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
  const place = rows.find((row) => row.type === 'place' && row.name === 'Corner shop')
  expect(place.categoryId).toBe('food')
  expect(place.latitude).toBe(54.71)
  expect(place.longitude).toBe(20.45)
  expect(rows.filter((row) => row.type === 'transaction' && row.placeId === place.id && row.categoryId === 'food')).toHaveLength(2)
})

// Exercises the production provider, not the Storybook memory adapter.
test('place dialog saves through the production Budget provider and survives reload', async ({ app, vault }) => {
  test.setTimeout(90_000)
  await vault.writeData(
    storage,
    [
      { type: 'budget', version: 2 },
      { type: 'category', id: 'cafes', name: 'Cafes', kind: 'expense' },
    ]
      .map((row) => JSON.stringify(row))
      .join('\n') + '\n',
  )
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  if (await isMobileFrame(app)) await activeTypeKey(app).click()
  await app.getByRole('tree', { name: 'Budget sections' }).getByRole('treeitem', { name: 'Places', exact: true }).click()
  await app.getByRole('button', { name: 'New place', exact: true }).click()
  const create = app.getByRole('dialog', { name: 'New place', exact: true })
  await create.getByLabel('Name', { exact: true }).fill('Provider place')
  await create.getByRole('button', { name: 'Uncategorized', exact: true }).click()
  if (await isMobileFrame(app)) {
    const picker = app.getByRole('dialog', { name: 'Category', exact: true })
    await picker.getByText('Cafes', { exact: true }).click()
    await expect(picker).toBeHidden()
  } else {
    await app.getByRole('menuitem', { name: 'Cafes', exact: true }).click()
  }
  await expect(create.getByLabel('Name', { exact: true })).toHaveValue('Provider place')
  await create.getByLabel('Latitude', { exact: true }).fill('54.71')
  await create.getByLabel('Longitude', { exact: true }).fill('20.45')
  await create.getByRole('button', { name: 'Save place', exact: true }).click()
  await expect(create).toBeHidden()
  await app.getByRole('button', { name: 'Edit Provider place', exact: true }).click()
  const edit = app.getByRole('dialog', { name: 'Edit place', exact: true })
  await expect(edit.getByLabel('Name', { exact: true })).toHaveValue('Provider place')
  await expect(edit.getByRole('button', { name: 'Cafes', exact: true })).toBeVisible()
  await edit.getByLabel('Name', { exact: true }).fill('Provider place updated')
  await edit.getByRole('button', { name: 'Save place', exact: true }).click()
  await expect(edit).toBeHidden()
  const records = (await vault.readData(storage))
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
  expect(records.filter((record) => record.type === 'place')).toEqual([
    expect.objectContaining({ name: 'Provider place updated', categoryId: 'cafes', latitude: 54.71, longitude: 20.45 }),
  ])
  await app.reload()
  await openType(app, 'Budget', 'arxhub.budget')
  if (await isMobileFrame(app)) await activeTypeKey(app).click()
  await app.getByRole('tree', { name: 'Budget sections' }).getByRole('treeitem', { name: 'Places', exact: true }).click()
  await expect(app.getByRole('button', { name: 'Edit Provider place updated', exact: true })).toBeVisible()
})
