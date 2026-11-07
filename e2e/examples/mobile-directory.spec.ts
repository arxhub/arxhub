import { expect, test } from '@playwright/test'

for (const viewport of [
  { width: 320, height: 455 },
  { width: 412, height: 840 },
]) {
  test(`mobile ${viewport.width}: leading Back and compact Edit align with content and restore focus`, async ({ page }, testInfo) => {
    await page.setViewportSize(viewport)
    await page.goto('/iframe.html?id=layouts-directory--mobile-light&viewMode=story')
    await page.getByRole('button', { name: /Работа/ }).click()
    const header = page.locator('header')
    const back = header.getByRole('button', { name: 'К списку', exact: true })
    const edit = header.getByRole('button', { name: 'Редактировать', exact: true })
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
    expect(geometry).toHaveLength(3)
    expect(geometry[0].width).toBe(48)
    expect(geometry[0].height).toBe(48)
    expect(geometry[2].width).toBe(48)
    expect(geometry[2].height).toBe(48)
    expect(geometry[0].x + geometry[0].width).toBeLessThanOrEqual(geometry[1].x)
    expect(geometry[1].x + geometry[1].width).toBeLessThanOrEqual(geometry[2].x)
    const content = await page.locator('.body-content').boundingBox()
    const backGlyph = await back.locator('svg').boundingBox()
    const editGlyph = await edit.locator('svg').boundingBox()
    const detailHeading = await page.getByRole('heading', { name: 'Работа', exact: true }).boundingBox()
    if (!content || !backGlyph || !editGlyph || !detailHeading) throw new Error('Header or detail geometry is missing')
    // The 20px glyph optically overhangs the body's 16px inset by 2px inside its 48px target.
    expect(detailHeading.x).toBe(16)
    expect(backGlyph.x).toBe(detailHeading.x - 2)
    expect(viewport.width - (editGlyph.x + editGlyph.width)).toBe(backGlyph.x)
    expect(content.x + content.width).toBe(viewport.width)
    expect(await header.evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true)
    await expect(title).toBeVisible()
    await expect(edit).toHaveText('')
    await testInfo.attach('mobile-header-geometry', { body: JSON.stringify(geometry), contentType: 'application/json' })
    await page.screenshot({ path: testInfo.outputPath('mobile-details.png') })

    await edit.click()
    const name = page.getByRole('textbox', { name: 'Название', exact: true })
    await expect(name).toBeFocused()
    await name.fill('Не сохранять')
    await page.getByRole('button', { name: 'Отмена', exact: true }).click()
    await expect(page.getByRole('heading', { name: 'Работа', exact: true })).toBeVisible()
    await expect(edit).toBeFocused()
    await edit.click()
    await name.fill('Команда')
    await page.getByRole('button', { name: 'Сохранить', exact: true }).click()
    await expect(page.getByRole('heading', { name: 'Команда', exact: true })).toBeVisible()
    await expect(edit).toBeFocused()
    await back.click()
    await expect(page.getByRole('button', { name: /Команда/ })).toBeFocused()
    expect(await page.locator('.example-frame').evaluate((element) => element.scrollWidth <= element.clientWidth)).toBe(true)
  })
}
