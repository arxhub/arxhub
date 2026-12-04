import { expect, test } from '@playwright/test'

for (const frame of ['desktop', 'mobile']) {
  test(`${frame}: isolated search and SQL actions use fresh memory ports`, async ({ page }) => {
    await page.setViewportSize(frame === 'mobile' ? { width: 412, height: 840 } : { width: 1440, height: 1000 })
    await page.goto(`/iframe.html?id=plugin-search-${frame}--search&viewMode=story`)
    await page.getByRole('textbox', { name: 'Поиск', exact: true }).fill('План')
    await expect(page.getByText('План проекта', { exact: true })).toBeVisible()
    await page.getByText('План проекта', { exact: true }).click()
    await expect(page.getByRole('status')).toContainText('Работа/План.arx')
    await page.getByRole('textbox', { name: 'Поиск', exact: true }).fill('Отсутствует')
    await expect(page.getByText('План проекта', { exact: true })).toHaveCount(0)
    await page.reload()
    await expect(page.getByRole('textbox', { name: 'Поиск', exact: true })).toHaveValue('')

    await page.goto(`/iframe.html?id=plugin-search-${frame}--console&viewMode=story`)
    await page.getByRole('button', { name: 'Выполнить', exact: true }).click()
    await expect(page.getByRole('cell', { name: 'План проекта', exact: true })).toBeVisible()
    await page.goto(`/iframe.html?id=plugin-search-${frame}--console-error&viewMode=story`)
    await page.getByRole('button', { name: 'Выполнить', exact: true }).click()
    await expect(page.getByTestId('sql-console')).toContainText('Разрешено только чтение')

    await page.goto(`/iframe.html?id=plugin-search-${frame}--settings&viewMode=story`)
    await page.getByRole('spinbutton', { name: 'Предел строк' }).fill('25')
    await page.getByRole('button', { name: 'Сохранить и применить', exact: true }).click()
    await expect(page.getByText('Настройки сохранены', { exact: true })).toBeVisible()
  })
}
