import { expect, test } from '@playwright/test'

for (const viewport of [
  { width: 320, height: 455 },
  { width: 412, height: 840 },
]) {
  test(`mobile ${viewport.width}: Back and floating Edit restore focus`, async ({ page }, testInfo) => {
    await page.setViewportSize(viewport)
    await page.goto('/iframe.html?id=layouts-directory--mobile-light&viewMode=story')
    const work = page.getByRole('button', { name: /Работа/ })
    await expect(work).toBeVisible()
    expect((await work.boundingBox())?.height).toBe(72)
    await work.click()
    const header = page.locator('header')
    const back = header.getByRole('button', { name: 'К списку', exact: true })
    const edit = page.getByRole('button', { name: 'Редактировать', exact: true })
    const title = header.getByRole('heading', { name: 'Коллекция', exact: true })
    await expect(back).toBeVisible()
    await expect(edit).toBeVisible()
    expect((await header.boundingBox())?.height).toBe(64)
    const geometry = await header.evaluate((element) => {
      const boxes = [...element.querySelectorAll('button, h1')].map((node) => {
        const { x, y, width, height } = node.getBoundingClientRect()
        return {
          x,
          y,
          width,
          height,
          label: node.getAttribute('aria-label') || node.textContent,
          background: getComputedStyle(node).backgroundColor,
        }
      })
      return boxes
    })
    expect(geometry).toHaveLength(2)
    expect(geometry[0].width).toBe(48)
    expect(geometry[0].height).toBe(48)
    expect(geometry[0].x + geometry[0].width).toBeLessThanOrEqual(geometry[1].x)
    const content = await page.locator('.body-content').boundingBox()
    const backGlyph = await back.locator('svg').boundingBox()
    const editBox = await edit.boundingBox()
    const detailHeading = await page.getByRole('heading', { name: 'Работа', exact: true }).boundingBox()
    if (!content || !backGlyph || !editBox || !detailHeading) throw new Error('Header or detail geometry is missing')
    // The 20px glyph optically overhangs the body's 16px inset by 2px inside its 48px target.
    expect(detailHeading.x).toBe(16)
    expect(backGlyph.x).toBe(detailHeading.x - 2)
    expect(editBox.width).toBeGreaterThanOrEqual(48)
    expect(editBox.height).toBeGreaterThanOrEqual(48)
    expect(viewport.height - (editBox.y + editBox.height)).toBe(16)
    expect(content.x + content.width).toBe(viewport.width)
    expect(await header.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true)
    await expect(title).toBeVisible()
    await expect(edit).toHaveText('')
    await testInfo.attach('mobile-header-geometry', { body: JSON.stringify(geometry), contentType: 'application/json' })
    await page.screenshot({ path: testInfo.outputPath('mobile-details.png') })

    await edit.click()
    const name = page.getByRole('textbox', { name: 'Название', exact: true })
    await expect(name).toBeFocused()
    await expect(name).toHaveAttribute('aria-required', 'true')
    await expect(page.locator('label', { hasText: 'Название *' })).toBeVisible()
    await expect(page.getByText('Необязательно', { exact: true })).toHaveCount(0)
    await name.fill('Не сохранять')
    await expect(page.getByRole('button', { name: 'Отмена', exact: true })).toHaveCount(0)
    const save = page.getByRole('button', { name: 'Сохранить', exact: true })
    const saveBox = await save.boundingBox()
    expect(saveBox!.y + saveBox!.height).toBeLessThanOrEqual(viewport.height)
    await page.getByRole('button', { name: 'К коллекции', exact: true }).click()
    await expect(page.getByRole('heading', { name: 'Работа', exact: true })).toBeVisible()
    await expect(edit).toBeFocused()
    await edit.click()
    await name.fill('')
    await save.click()
    await expect(page.getByText('Введите название коллекции').first()).toBeVisible()
    await name.fill('Команда')
    await save.click()
    await expect(page.getByRole('heading', { name: 'Команда', exact: true })).toBeVisible()
    await expect(edit).toBeFocused()
    await edit.click()
    await name.fill('Черновик')
    await page.goBack()
    await expect(page.getByRole('heading', { name: 'Команда', exact: true })).toBeVisible()
    await back.click()
    await expect(page.getByRole('button', { name: /Команда/ })).toBeFocused()
    await page.getByRole('button', { name: /Путешествия и места, куда хочется вернуться/ }).click()
    await expect(page.getByRole('heading', { name: 'Путешествия и места, куда хочется вернуться', exact: true })).toBeVisible()
    expect(await page.locator('.example-frame').evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true)
  })
}
