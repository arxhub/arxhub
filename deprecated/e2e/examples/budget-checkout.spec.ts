import { expect, test } from '@playwright/test'

for (const [width, theme] of [
  [320, 'light'],
  [412, 'dark'],
] as const) {
  test(`checkout expense at ${width}px in ${theme}`, async ({ page }, info) => {
    await page.setViewportSize({ width, height: 640 })
    await page.clock.setFixedTime(new Date('2026-11-21T12:00:00'))
    await page.goto(`/iframe.html?id=plugins-budget-mobile--checkout-expense&viewMode=story&globals=theme:${theme}`)
    const form = page.getByRole('dialog')
    const button = (name: string) => form.getByRole('button', { name, exact: true })
    const save = button('Добавить расход')
    await form.getByRole('button', { name: /Магазин у дома/ }).click()
    await expect(form).toHaveAccessibleName('Магазин у дома')
    await expect(save).toBeDisabled()
    for (const digit of ['4', '2', '8', '.', '5', '0']) await button(digit).click()
    await expect(form.getByRole('button', { name: /Счёт.*Сбербанк/ })).toBeInViewport({ ratio: 1 })
    await expect(form.getByRole('button', { name: /Категория.*Продукты/ })).toBeInViewport({ ratio: 1 })
    await expect(button('Удалить последнюю цифру')).toBeInViewport({ ratio: 1 })
    await expect(save).toBeInViewport({ ratio: 1 })
    await page.screenshot({ path: info.outputPath('checkout.png') })
    await form.getByRole('button', { name: /^Категория/ }).click()
    await expect(form).toContainText('428,50 ₽')
    await button('Досуг').click()
    await expect(form.getByLabel('Сумма', { exact: true })).toHaveValue('428.50')
    if (width === 412) {
      await button('Подробности операции').click()
      await form.getByLabel('Название', { exact: false }).first().fill('Покупка у кассы')
      await button('Назад').click()
      await expect(form.getByLabel('Сумма', { exact: true })).toHaveValue('428.50')
    }
    await save.click()
    await expect(form).toBeHidden()
    const entry = page.getByTestId('budget-transactions').getByRole('button', { name: /428,50/ })
    await expect(entry).toContainText('Досуг')
    if (width === 412) await expect(entry).toContainText('Покупка у кассы')
    await page.getByTestId('object-bar').getByRole('button', { name: 'Новая операция' }).click()
    await button('Без места').click()
    await button('7').click()
    await button('Назад').click()
    await button('Назад').click()
    const confirm = page.getByRole('button', { name: 'Продолжить ввод' })
    await confirm.click()
    await button('Без места').click()
    await expect(form.getByLabel('Сумма', { exact: true })).toHaveValue('7')
    await save.click()
    await expect(form).toBeHidden()
    await expect(page.getByTestId('budget-transactions').getByRole('button', { name: /Без категории.*7,00/ })).toBeVisible()
  })
}
