import { expect, type Page, test } from '@playwright/test'

const browserErrors = new WeakMap<Page, string[]>()
test.beforeEach(({ page }) => {
  const errors: string[] = []
  browserErrors.set(page, errors)
  page.on('pageerror', (error) => errors.push(error.message))
})
test.afterEach(({ page }) => {
  expect(browserErrors.get(page)).toEqual([])
})

const cardName = 'Основная карта для повседневных покупок и совместных семейных расходов'
async function launch(page: Page, mobile: boolean, extra = '') {
  await page.goto(`/budget-prototype.html?frame=${mobile ? 'mobile' : 'desktop'}${extra}`)
  await expect(page.getByTestId(mobile ? 'mobile-prototype' : 'desktop-prototype')).toBeVisible()
}
const screen = (page: Page) => page.locator('[data-screen]')
async function digits(page: Page, value: string) {
  for (const digit of value) await page.getByTestId(`key-${digit}`).click()
}
async function newTransaction(page: Page, kind = 'Expense') {
  await page.getByTestId('new-transaction').click()
  await screen(page).getByRole('button', { name: kind, exact: true }).click()
}
async function confirm(page: Page, value: string) {
  await digits(page, value)
  await page.getByTestId('confirm-amount').click()
  await screen(page).getByRole('button', { name: 'Without category / Skip', exact: true }).click()
}
async function back(page: Page, mobile: boolean) {
  if (mobile) await page.getByRole('button', { name: 'Back', exact: true }).first().click()
  else await page.getByRole('button', { name: 'Back', exact: true }).last().click()
}

test('five-action optional expense, income and no backend writes', async ({ page, isMobile }) => {
  const writes: string[] = []
  page.on('request', (request) => {
    if (!['GET', 'HEAD'].includes(request.method()) || /\/api\//.test(request.url())) writes.push(request.url())
  })
  await launch(page, isMobile)
  const rows = page.locator('[data-testid^="transaction-"]')
  const before = await rows.count()
  // Five controls: New → Expense → Confirm → Skip → Add; digit taps are excluded by the UX contract.
  await newTransaction(page)
  await confirm(page, '125.50')
  await expect(page.getByTestId('transaction-title')).toHaveValue('')
  await page.getByTestId('add-transaction').click()
  await expect(rows).toHaveCount(before + 1)
  await newTransaction(page, 'Income')
  await confirm(page, '200')
  await page.getByTestId('add-transaction').click()
  await expect(rows).toHaveCount(before + 2)
  await page.reload()
  await expect(rows).toHaveCount(before)
  expect(writes).toEqual([])
})

test('calculator apply and cancel keep the confirmed amount; edit autosaves', async ({ page, isMobile }) => {
  await launch(page, isMobile)
  await page.getByTestId('transaction-groceries').click()
  await expect(screen(page)).toHaveAttribute('data-screen', 'edit')
  await page.getByTestId('edit-amount').click()
  await page.getByTestId('amount-input').focus()
  await page.keyboard.press('9')
  await expect(page.getByTestId('amount-input')).toHaveValue('9')
  await back(page, isMobile)
  await expect(page.getByTestId('edit-amount')).toContainText('125.50')
  await page.getByTestId('edit-amount').click()
  await page.getByRole('button', { name: 'Calculator', exact: true }).click()
  await page.getByTestId('calculator-input').fill('2*(3+4)')
  await page.getByRole('button', { name: 'Calculate', exact: true }).click()
  await expect(page.getByTestId('calculator-result')).toContainText('14.00')
  await page.getByRole('button', { name: 'Use result', exact: true }).click()
  await expect(screen(page)).toHaveAttribute('data-screen', 'amount')
  await expect(page.getByTestId('amount-input')).toHaveValue('14.00')
  await page.getByTestId('confirm-amount').click()
  await expect(screen(page)).toHaveAttribute('data-screen', 'edit')
  await page.getByTestId('transaction-title').fill('Updated purchase')
  await back(page, isMobile)
  await expect(page.getByTestId('transaction-groceries')).toContainText('Updated purchase')
  await page.getByTestId('transaction-groceries').click()
  await expect(page.getByTestId('edit-amount')).toContainText('14.00')
  await expect(screen(page)).toContainText('Legacy fiscal metadata retained')
})

test('transfer recipient restrictions, one row, unchanged income and expenses', async ({ page, isMobile }) => {
  await launch(page, isMobile)
  const income = await page.getByTestId('income-total').textContent()
  const expense = await page.getByTestId('expense-total').textContent()
  const before = await page.locator('[data-testid^="transaction-"]').count()
  await newTransaction(page, 'Transfer')
  await confirm(page, '500')
  await expect(page.getByTestId('add-transaction')).toBeDisabled()
  await screen(page)
    .getByRole('button', { name: /^Recipient/ })
    .click()
  await expect(screen(page).getByRole('button', { name: new RegExp(cardName) })).toBeDisabled()
  await expect(screen(page).getByRole('button', { name: /Travel savings/ })).toBeDisabled()
  await expect(screen(page)).toContainText('Different currency')
  await screen(page)
    .getByRole('button', { name: /Наличные/ })
    .click()
  await page.getByTestId('add-transaction').click()
  await expect(page.locator('[data-testid^="transaction-"]')).toHaveCount(before + 1)
  await expect(page.getByTestId('income-total')).toHaveText(income)
  await expect(page.getByTestId('expense-total')).toHaveText(expense)
})

test('account and category entry, picker return, duplicate and delete', async ({ page, isMobile }) => {
  await launch(page, isMobile)
  await page.getByText('Accounts', { exact: true }).click()
  await page.getByRole('button', { name: new RegExp(cardName) }).click()
  // Four controls: Expense → Confirm → Skip → Add.
  await page.getByRole('button', { name: 'Expense', exact: true }).click()
  await confirm(page, '10')
  await screen(page)
    .getByRole('button', { name: /^Account/ })
    .click()
  await back(page, isMobile)
  await expect(screen(page)).toHaveAttribute('data-screen', 'edit')
  await page.getByTestId('add-transaction').click()
  await page.getByTestId('transaction-groceries').click()
  await page.getByRole('button', { name: 'More', exact: true }).click()
  await page.getByRole('button', { name: 'Duplicate', exact: true }).click()
  const copies = page.getByRole('button', { name: /Покупки на неделю/ })
  await expect(copies).toHaveCount(2)
  await copies.first().click()
  await expect(screen(page)).not.toContainText('Legacy fiscal metadata retained')
  await page.getByRole('button', { name: 'More', exact: true }).click()
  await page.getByRole('button', { name: 'Delete', exact: true }).click()
  await expect(page.getByRole('dialog')).toContainText('Delete this transaction?')
  await page.getByRole('button', { name: 'Delete', exact: true }).click()
  await expect(copies).toHaveCount(1)
  await page.getByText('Overview', { exact: true }).click()
  await page.getByTestId('expense-total').click()
  await expect(page.getByRole('img', { name: 'Category statistics' })).toBeVisible()
  await page.getByRole('button', { name: /Продукты и покупки/ }).click()
  await expect(page.getByTestId('transaction-groceries')).toBeVisible()
  await page.getByRole('button', { name: 'Expense', exact: true }).click()
  await digits(page, '25')
  await page.getByTestId('confirm-amount').click()
  await expect(screen(page)).toHaveAttribute('data-screen', 'edit')
  await expect(screen(page).getByRole('button', { name: /^Category/ })).toContainText('Продукты и покупки')
})

test('empty fixture creates first account and category inline', async ({ page, isMobile }) => {
  await launch(page, isMobile, '&fixture=empty')
  await page.getByRole('button', { name: 'Create account', exact: true }).click()
  await page.getByTestId('entity-name').fill('Everyday')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await page.getByText('Overview', { exact: true }).click()
  await newTransaction(page)
  await digits(page, '100')
  await page.getByTestId('confirm-amount').click()
  await page.getByRole('button', { name: 'Create category', exact: true }).click()
  await page.getByTestId('entity-name').fill('Food')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(screen(page)).toHaveAttribute('data-screen', 'edit')
  await page.getByTestId('add-transaction').click()
  await expect(page.getByRole('button', { name: /Food/ })).toBeVisible()
})

for (const theme of ['light', 'dark']) {
  for (const width of [320, 375, 412, 1280]) {
    test(`viewport ${width} ${theme}: long names and visible amount footer`, async ({ page, isMobile }, testInfo) => {
      test.skip(isMobile !== width < 640, 'Each project verifies its own frame.')
      await page.setViewportSize({ width, height: width < 640 ? 740 : 900 })
      await launch(page, isMobile, `&theme=${theme}`)
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
      await expect(page.getByTestId('new-transaction')).toBeInViewport()
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true)
      await page.screenshot({ path: testInfo.outputPath(`overview-${width}-${theme}.png`) })
      await newTransaction(page)
      await digits(page, '125.50')
      await expect(page.getByTestId('confirm-amount')).toBeInViewport()
      const dialog = page.getByRole('dialog')
      const bounds = await dialog.boundingBox()
      expect(bounds?.x).toBeGreaterThanOrEqual(0)
      expect((bounds?.x ?? 0) + (bounds?.width ?? 0)).toBeLessThanOrEqual(width)
      await page.screenshot({ path: testInfo.outputPath(`amount-${width}-${theme}.png`) })
    })
  }
}
