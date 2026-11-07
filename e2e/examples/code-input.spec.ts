import { expect, test } from '@playwright/test'

const CODE = '123456'
async function openStory(page: import('@playwright/test').Page, plugin: string, frame: string, state: string) {
  await page.goto(`/iframe.html?id=plugin-${plugin}-${frame}--${state}&viewMode=story`)
}
async function noDesktopPad(page: import('@playwright/test').Page) {
  await expect(page.locator('[data-testid^="pin-key-"]')).toHaveCount(0)
}

test('desktop legacy code uses a normal field and Enter, with no keypad after focus', async ({ page }) => {
  await openStory(page, 'keystore', 'desktop', 'legacy')
  const input = page.getByTestId('unlock-code')
  await expect(input).toBeVisible()
  await input.focus()
  await noDesktopPad(page)
  await input.fill('12letters3')
  await expect(input).toHaveValue('123')
  await input.fill(CODE)
  await expect(page.getByText('Сохранено', { exact: true })).toHaveCount(0)
  await input.press('Enter')
  await expect(page.getByText('Сохранено', { exact: true })).toBeVisible()
})

test('desktop unlock retains invalid-code feedback and six-digit submission', async ({ page }) => {
  await openStory(page, 'keystore', 'desktop', 'unlock')
  const input = page.getByTestId('unlock-code')
  await expect(input).toBeVisible()
  await input.fill('000000')
  await expect(page.locator('.pin [role="alert"]')).not.toBeEmpty()
  await expect(input).toHaveValue('')
  await expect(input).toHaveAttribute('aria-invalid', 'true')
  await input.fill('12345')
  await input.press('Enter')
  await expect(page.getByText('Сохранено', { exact: true })).toHaveCount(0)
  await noDesktopPad(page)
  await input.fill(CODE)
  await expect(page.getByText('Сохранено', { exact: true })).toBeVisible()
})

test('desktop setup keeps confirmation and mismatch handling without a keypad', async ({ page }) => {
  await openStory(page, 'keystore', 'desktop', 'setup')
  await page.getByTestId('setup-lock-code').fill(CODE)
  const repeat = page.getByTestId('confirm-lock-code')
  await expect(repeat).toBeFocused()
  await repeat.fill('654321')
  await expect(page.locator('.pin [role="alert"]')).not.toBeEmpty()
  await expect(repeat).toHaveValue('')
  await noDesktopPad(page)
  await repeat.fill(CODE)
  await expect(page.getByText('Сохранено', { exact: true })).toBeVisible()
})

test('desktop Security phrase confirmation takes a physical keyboard and cancels normally', async ({ page }) => {
  await openStory(page, 'protection', 'desktop', 'phrase')
  const entry = page.getByTestId('reentry-code')
  await expect(entry).toBeFocused()
  await noDesktopPad(page)
  await entry.fill(CODE)
  await expect(page.getByTestId('recovery-phrase')).toContainText('abandon')
  await page.getByTestId('phrase-done').click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
})

test('desktop Security code change keeps all three entry steps without a keypad', async ({ page }) => {
  await openStory(page, 'protection', 'desktop', 'change-code')
  for (const id of ['reentry-code', 'new-unlock-code', 'repeat-unlock-code']) {
    const input = page.getByTestId(id)
    await expect(input).toBeFocused()
    await noDesktopPad(page)
    await input.fill(CODE)
  }
  await expect(page.getByText('Сохранено', { exact: true })).toBeVisible()
})

for (const state of ['unlock', 'setup', 'phrase']) {
  test(`mobile ${state} retains its on-screen keypad`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await openStory(page, state === 'phrase' ? 'protection' : 'keystore', 'mobile', state)
    await expect(page.getByTestId('mobile-pin-entry')).toBeVisible()
    for (const digit of CODE) await page.getByTestId(`pin-key-${digit}`).click()
    if (state === 'setup') {
      await expect(page.getByTestId('confirm-lock-code')).toBeAttached()
      for (const digit of CODE) await page.getByTestId(`pin-key-${digit}`).click()
    }
    if (state === 'phrase') await expect(page.getByTestId('recovery-phrase')).toContainText('abandon')
    else await expect(page.getByText('Сохранено', { exact: true })).toBeVisible()
  })
}
