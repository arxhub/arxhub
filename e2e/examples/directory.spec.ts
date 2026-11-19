import { expect, test } from '@playwright/test'

test('sidebar navigation remounts the frame and local drafts', async ({ page }) => {
  await page.goto('/?path=/story/layouts-directory--desktop-light')
  const preview = page.frameLocator('#storybook-preview-iframe')
  const name = preview.getByRole('textbox', { name: 'Название', exact: true })
  await preview.getByRole('button', { name: /Работа/ }).click()
  await preview.getByRole('button', { name: 'Редактировать' }).click()
  await name.fill('Несохранённый черновик')

  for (const frame of ['mobile', 'desktop']) {
    for (const id of [`${frame}-макеты`, `${frame}-макеты-список-и-детали`]) {
      const folder = page.locator(`[id="${id}"]`)
      if ((await folder.getAttribute('aria-expanded')) === 'false') await folder.click()
    }
    await page.locator(`a[href="/?path=/story/layouts-directory--${frame}-light"]`).click()
    await expect(preview.locator('html')).toHaveAttribute('data-theme', 'light')
    await expect(preview.locator('.example-frame')).toHaveClass(`example-frame ${frame}`)
    await expect(name).toHaveCount(0)
    await expect(preview.getByRole('textbox', { name: 'Найти коллекцию' })).toHaveValue('')
    await preview.getByRole('button', { name: /Работа/ }).click()
    await preview.getByRole('button', { name: 'Редактировать' }).click()
    await expect(name).toHaveValue('Работа')
    await name.fill('Несохранённый черновик')
  }
})

for (const frame of ['desktop', 'mobile']) {
  for (const theme of ['light', 'dark']) {
    test(`${frame} ${theme}: controls`, async ({ page }) => {
      await page.goto(`/?path=/story/ui-controls--${frame}-light&globals=theme:${theme}`)
      const preview = page.frameLocator('#storybook-preview-iframe')
      await expect(preview.getByRole('heading', { name: 'Элементы управления', exact: true })).toBeVisible()
      await expect(preview.locator('html')).toHaveAttribute('data-theme', theme)
      await expect(preview.locator('.example-frame')).toHaveClass(`example-frame ${frame}`)
      await preview.getByRole('textbox', { name: 'Название', exact: true }).fill('')
      await expect(preview.getByText('Введите название', { exact: true })).toBeVisible()
    })

    test(`${frame} ${theme}: search, edit, validate, cancel and reset`, async ({ page }) => {
      const errors: string[] = []
      page.on('pageerror', (error) => errors.push(error.message))
      await page.goto(`/?path=/story/layouts-directory--${frame}-light&globals=theme:${theme}`)
      const preview = page.frameLocator('#storybook-preview-iframe')
      await expect(preview.getByRole('heading', { name: 'Коллекции', exact: true })).toBeVisible()
      await expect(preview.locator('html')).toHaveAttribute('data-theme', theme)
      const search = preview.getByRole('textbox', { name: 'Найти коллекцию' })
      await search.fill('нет такой коллекции')
      await expect(preview.getByText('Ничего не найдено')).toBeVisible()
      await search.fill('Работа')
      await preview.getByRole('button', { name: /Работа/ }).click()
      await preview.getByRole('button', { name: 'Редактировать' }).click()
      const name = preview.getByRole('textbox', { name: 'Название', exact: true })
      await expect(name).toBeFocused()
      await name.fill('   ')
      await preview.getByRole('button', { name: 'Сохранить' }).click()
      await expect(preview.getByRole('alert')).toHaveText('Введите название коллекции')
      await name.fill('  Команда  ')
      await preview.getByRole('button', { name: 'Сохранить' }).click()
      await expect(preview.getByRole('heading', { name: 'Команда', exact: true })).toBeVisible()
      await preview.getByRole('button', { name: 'Редактировать' }).click()
      await name.fill('Не сохранять')
      await preview.getByRole('button', { name: frame === 'mobile' ? 'К коллекции' : 'Отмена' }).click()
      await expect(preview.getByRole('heading', { name: 'Команда', exact: true })).toBeVisible()
      if (frame === 'mobile') await preview.getByRole('button', { name: 'К списку' }).click()
      await search.fill('Команда')
      await expect(preview.getByRole('button', { name: /Команда/ })).toBeVisible()
      await search.fill('')
      await preview.getByRole('button', { name: /Путешествия и места/ }).click()
      await expect(preview.getByRole('heading', { name: 'Путешествия и места, куда хочется вернуться' })).toBeVisible()
      expect(await preview.locator('.example-frame').evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
      await page.screenshot({ path: `test-results/examples-${frame}-${theme}.png` })
      await page.reload()
      await expect(preview.getByRole('button', { name: /Работа/ })).toBeVisible()
      expect(errors).toEqual([])
    })
  }
  test(`${frame}: empty`, async ({ page }) => {
    await page.goto(`/?path=/story/layouts-directory--${frame}-empty`)
    await expect(page.frameLocator('#storybook-preview-iframe').getByText('Коллекций пока нет')).toBeVisible()
  })
}
