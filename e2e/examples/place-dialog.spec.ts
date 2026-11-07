import { test as base, expect } from '@playwright/test'

const test = base.extend<{ isolatedNetwork: undefined }>({
  isolatedNetwork: [
    async ({ page }, use) => {
      const unexpected: string[] = []
      page.on('request', (request) => {
        if (!['fetch', 'xhr'].includes(request.resourceType())) return
        const path = new URL(request.url()).pathname
        if (/^\/(index|project|manifest)\.json$/.test(path) || path.startsWith('/__arxhub_review')) return
        unexpected.push(`${request.method()} ${request.url()}`)
      })
      await use(undefined)
      expect(unexpected, 'The memory-backed story must not request backend or vault data').toEqual([])
    },
    { auto: true },
  ],
})

for (const frame of ['desktop', 'mobile']) {
  test(`${frame}: an initially open edit uses the injected place`, async ({ page }) => {
    await page.goto(`/?path=/story/budget-place-dialog--${frame}-light-edit`)
    const preview = page.frameLocator('#storybook-preview-iframe')
    await expect(preview.getByRole('heading', { name: 'Изменить место', exact: true })).toBeVisible()
    await expect(preview.getByRole('textbox', { name: 'Название', exact: true })).toHaveValue('Кофейня у парка')
    await expect(preview.getByRole('textbox', { name: 'Широта', exact: true })).toHaveValue('54.7104')
    await expect(preview.getByRole('textbox', { name: 'Долгота', exact: true })).toHaveValue('20.4522')
    if (frame === 'mobile') {
      await expect(preview.getByRole('button', { name: 'Кафе', exact: true })).toBeVisible()
      const geometry = await preview.getByRole('dialog').evaluate((element) => {
        const { x, y, width, height } = element.getBoundingClientRect()
        return { bounds: [x, y, width, height], viewport: [0, 0, innerWidth, innerHeight] }
      })
      expect(geometry.bounds).toEqual(geometry.viewport)
      await expect(preview.locator('[aria-haspopup="menu"]')).toHaveCount(0)
      await expect(preview.getByRole('button', { name: 'Отмена', exact: true })).toHaveCount(0)
    } else await expect(preview.getByRole('button', { name: 'Кафе', exact: true })).toBeVisible()
  })

  test(`${frame}: validation keeps the form open and accepts decimal commas`, async ({ page }) => {
    await page.goto(`/?path=/story/budget-place-dialog--${frame}-light-new`)
    const preview = page.frameLocator('#storybook-preview-iframe')
    const save = preview.getByRole('button', { name: 'Сохранить место', exact: true })
    await save.click()
    await expect(preview.getByRole('alert')).toHaveText('Введите название места.')
    await preview.getByRole('textbox', { name: 'Название', exact: true }).fill('  Новое место  ')
    const latitude = preview.getByRole('textbox', { name: 'Широта', exact: true })
    const longitude = preview.getByRole('textbox', { name: 'Долгота', exact: true })
    await latitude.fill('54,7104')
    await save.click()
    await expect(preview.getByRole('alert')).toContainText('Укажите и широту, и долготу')
    await latitude.fill('91')
    await longitude.fill('20,4522')
    await save.click()
    await expect(preview.getByRole('alert')).toHaveText('Широта должна быть от -90 до 90.')
    await latitude.fill('54,7104')
    await longitude.fill('181')
    await save.click()
    await expect(preview.getByRole('alert')).toHaveText('Долгота должна быть от -180 до 180.')
    await longitude.fill('20,4522')
    if (frame === 'mobile') {
      await preview.getByRole('button', { name: 'Без категории', exact: true }).click()
      const picker = preview.getByRole('dialog', { name: 'Категория', exact: true })
      await picker.getByText('Продукты', { exact: true }).click()
      await expect(picker).toBeHidden()
      await expect(preview.getByRole('button', { name: 'Продукты', exact: true })).toBeVisible()
    }
    await save.click()
    await expect(save).toHaveCount(0)
    await expect(preview.getByTestId('place-saved-result')).toContainText(
      frame === 'mobile' ? 'Новое место · groceries · 54.7104 · 20.4522' : 'Новое место · · 54.7104 · 20.4522',
    )
  })

  test(`${frame}: empty categories and story remounts use fresh memory state`, async ({ page }) => {
    await page.goto(`/?path=/story/budget-place-dialog--${frame}-light-edit`)
    const preview = page.frameLocator('#storybook-preview-iframe')
    const name = preview.getByRole('textbox', { name: 'Название', exact: true })
    await name.fill('Несохранённый черновик')
    await page.locator(`a[href="/?path=/story/budget-place-dialog--${frame}-light-no-categories"]`).click()
    await expect(name).toHaveValue('')
    if (frame === 'mobile') {
      await preview.getByRole('button', { name: 'Без категории', exact: true }).click()
      const picker = preview.getByRole('dialog', { name: 'Категория', exact: true })
      await expect(picker.getByRole('radio')).toHaveCount(1)
      await expect(picker.getByRole('radio', { name: 'Без категории', exact: true })).toBeChecked()
      await picker.getByText('Без категории', { exact: true }).click()
      await expect(picker).toBeHidden()
    } else {
      await preview.getByRole('button', { name: 'Без категории', exact: true }).click()
      await expect(preview.getByRole('menuitem')).toHaveCount(1)
      await preview.getByRole('menuitem', { name: 'Без категории', exact: true }).click()
    }
    await page.locator(`a[href="/?path=/story/budget-place-dialog--${frame}-light-edit"]`).click()
    await expect(name).toHaveValue('Кофейня у парка')
  })

  test(`${frame}: pending saves disable edits and cancellation until completion`, async ({ page }) => {
    await page.goto(`/?path=/story/budget-place-dialog--${frame}-saving`)
    const preview = page.frameLocator('#storybook-preview-iframe')
    await preview.getByRole('button', { name: 'Сохранить место', exact: true }).click()
    await expect(preview.getByRole('textbox', { name: 'Название', exact: true })).toBeDisabled()
    await expect(preview.getByRole('button', { name: frame === 'mobile' ? 'Назад' : 'Отмена', exact: true })).toBeDisabled()
    await expect(preview.getByRole('button', { name: 'Сохранение…', exact: true })).toBeDisabled()
    if (frame === 'mobile') {
      for (let attempt = 0; attempt < 2; attempt++) {
        await preview.locator('html').evaluate(
          () =>
            new Promise<void>((resolve) => {
              window.addEventListener('popstate', () => queueMicrotask(resolve), { once: true })
              history.back()
            }),
        )
        await expect(preview.getByRole('button', { name: 'Сохранение…', exact: true })).toBeDisabled()
      }
    }
    await preview.locator('body').press('Escape')
    await expect(preview.getByRole('heading', { name: 'Изменить место', exact: true })).toBeVisible()
    await expect(preview.getByRole('status')).toContainText('Кофейня у парка')
    await expect(preview.getByRole('button', { name: 'Открыть форму места', exact: true })).toBeVisible()
  })

  test(`${frame}: a failed save keeps the draft and retry uses the same real form`, async ({ page }) => {
    await page.goto(`/?path=/story/budget-place-dialog--${frame}-save-error`)
    const preview = page.frameLocator('#storybook-preview-iframe')
    const name = preview.getByRole('textbox', { name: 'Название', exact: true })
    await name.fill('Черновик после ошибки')
    const save = preview.getByRole('button', { name: 'Сохранить место', exact: true })
    await save.click()
    await expect(preview.getByRole('alert')).toBeVisible()
    await expect(name).toHaveValue('Черновик после ошибки')
    await expect(save).toBeEnabled()
    await save.click()
    await expect(preview.getByRole('status')).toContainText('Черновик после ошибки')
    await expect(name).toHaveCount(0)
  })

  test(`${frame}: an old pending save cannot close a newly mounted edit`, async ({ page }) => {
    await page.goto(`/?path=/story/budget-place-dialog--${frame}-saving`)
    const preview = page.frameLocator('#storybook-preview-iframe')
    await preview.getByRole('textbox', { name: 'Название', exact: true }).fill('Старое сохранение')
    await preview.getByRole('button', { name: 'Сохранить место', exact: true }).click()
    await expect(preview.getByRole('button', { name: 'Сохранение…', exact: true })).toBeDisabled()
    await page.locator(`a[href="/?path=/story/budget-place-dialog--${frame}-light-edit"]`).click()
    await expect(preview.getByRole('heading', { name: 'Изменить место', exact: true })).toBeVisible()
    await expect(preview.getByRole('textbox', { name: 'Название', exact: true })).toHaveValue('Кофейня у парка')
    await expect(preview.getByRole('button', { name: 'Сохранить место', exact: true })).toBeEnabled()
    await expect(preview.getByRole('status')).toHaveCount(0)
  })

  test(`${frame}: the global theme toolbar preserves the draft and themes the teleported form`, async ({ page }) => {
    await page.goto(`/?path=/story/budget-place-dialog--${frame}-light-edit`)
    const preview = page.frameLocator('#storybook-preview-iframe')
    const name = preview.getByRole('textbox', { name: 'Название', exact: true })
    await name.fill('Черновик при смене темы')
    await name.evaluate((element) => {
      element.dataset.themeDraftSentinel = 'mounted'
    })
    const dialog = preview.getByRole('dialog')
    await expect(dialog).toBeVisible()
    await expect(preview.locator('.example-frame').getByRole('dialog')).toHaveCount(0)
    const light = await dialog.evaluate((element) => getComputedStyle(element).backgroundColor)

    await page.getByRole('button', { name: /^Тема / }).click()
    await expect(name).toHaveValue('Черновик при смене темы')
    await page.getByText('Тёмная', { exact: true }).click()
    await expect(preview.locator('html')).toHaveAttribute('data-arxhub-theme', 'default-dark')
    await expect(name).toHaveValue('Черновик при смене темы')
    await expect(name).toHaveAttribute('data-theme-draft-sentinel', 'mounted')
    await expect.poll(() => dialog.evaluate((element) => getComputedStyle(element).backgroundColor)).not.toBe(light)

    await page.getByRole('button', { name: /^Тема / }).click()
    await page.getByText('Светлая', { exact: true }).click()
    await expect(preview.locator('html')).toHaveAttribute('data-arxhub-theme', 'default')
    await expect(name).toHaveValue('Черновик при смене темы')
    await expect(name).toHaveAttribute('data-theme-draft-sentinel', 'mounted')
    await expect.poll(() => dialog.evaluate((element) => getComputedStyle(element).backgroundColor)).toBe(light)
    if (frame === 'desktop') {
      const iframe = await page.locator('#storybook-preview-iframe').boundingBox()
      if (!iframe) throw new Error('Story preview is not visible')
      await page.mouse.click(iframe.x + 32, iframe.y + 32)
    } else await preview.getByRole('button', { name: 'Назад', exact: true }).click()
    await expect(dialog).toBeHidden()
    await preview.getByRole('button', { name: 'Открыть форму места', exact: true }).click()
    await expect(dialog).toBeVisible()
    await preview.locator('body').press('Escape')
    await expect(dialog).toBeHidden()
  })
}

test('mobile: the category sheet preserves the draft and Back closes one layer at a time', async ({ page }) => {
  await page.goto('/?path=/story/budget-place-dialog--mobile-light-new')
  const preview = page.frameLocator('#storybook-preview-iframe')
  const form = preview.getByRole('dialog', { name: 'Новое место', exact: true })
  const picker = preview.getByRole('dialog', { name: 'Категория', exact: true })
  const name = form.getByRole('textbox', { name: 'Название', exact: true })
  await name.fill('Черновик с категорией')
  await form.getByRole('button', { name: 'Без категории', exact: true }).click()
  await expect(picker).toBeVisible()
  const geometry = await picker.getByRole('radiogroup', { name: 'Категория', exact: true }).evaluate((element) => {
    const parent = element.parentElement
    if (!parent) throw new Error('Category picker content is missing')
    const style = getComputedStyle(parent)
    return {
      available: parent.clientWidth - Number.parseFloat(style.paddingLeft) - Number.parseFloat(style.paddingRight),
      width: element.getBoundingClientRect().width,
      rows: [...element.querySelectorAll('[data-part="item"]')].map((row) => row.getBoundingClientRect().width),
    }
  })
  expect(geometry.available).toBeGreaterThan(560)
  expect(geometry.width).toBeCloseTo(geometry.available, 0)
  expect(geometry.rows).toHaveLength(3)
  for (const width of geometry.rows) expect(width).toBeCloseTo(geometry.available, 0)
  await picker.getByText('Продукты', { exact: true }).click()
  await expect(picker).toBeHidden()
  await expect(form).toBeVisible()
  await expect(name).toHaveValue('Черновик с категорией')
  await expect(preview.getByTestId('place-saved-result')).toHaveCount(0)
  const category = form.getByRole('button', { name: 'Продукты', exact: true })
  await category.click()
  await preview.locator('body').press('Escape')
  await expect(picker).toBeHidden()
  await expect(form).toBeVisible()
  await expect(name).toHaveValue('Черновик с категорией')

  await category.click()
  await expect(picker).toBeVisible()
  await preview.locator('html').evaluate(() => history.back())
  await expect(picker).toBeHidden()
  await expect(form).toBeVisible()
  await expect(name).toHaveValue('Черновик с категорией')
  await preview.locator('html').evaluate(() => history.back())
  await expect(form).toBeHidden()
})
