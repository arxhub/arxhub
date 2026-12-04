import { expect, test } from '@playwright/test'

for (const frame of ['desktop', 'mobile']) {
  test(`${frame}: search remains inside its list before and after focus`, async ({ page }) => {
    await page.setViewportSize({ width: frame === 'mobile' ? 390 : 1407, height: 844 })
    await page.goto(`/iframe.html?id=layouts-directory--${frame}-light&viewMode=story`)
    const input = page.getByRole('textbox', { name: 'Найти коллекцию' })
    await expect(input).toBeVisible()
    const original = await input.boundingBox()
    if (!original) throw new Error('Search input is not rendered')

    for (const state of ['rest', 'hover', 'focus', 'query', 'clear']) {
      if (state === 'hover') await input.hover()
      if (state === 'focus') await input.focus()
      if (state === 'query') {
        await input.fill('Работа')
        if (frame === 'mobile') {
          const clear = await page.getByRole('button', { name: 'Очистить поиск' }).boundingBox()
          const field = await input.boundingBox()
          expect(clear!.width).toBeGreaterThanOrEqual(48)
          expect(clear!.height).toBeGreaterThanOrEqual(48)
          expect(clear!.x + clear!.width).toBeLessThanOrEqual(field!.x + field!.width + 0.5)
          await page.getByRole('button', { name: 'Очистить поиск' }).hover()
          expect(await page.getByRole('button', { name: 'Очистить поиск' }).evaluate((el) => getComputedStyle(el).backgroundColor)).toBe(
            'rgba(0, 0, 0, 0)',
          )
        }
      }
      if (state === 'clear') await page.getByRole('button', { name: 'Очистить поиск' }).click()
      const geometry = await input.evaluate((element) => {
        const list = element.closest('.collection-list')
        const viewport = element.closest('[data-part="viewport"]')
        if (!list || !viewport) throw new Error('Search list or scroll viewport is missing')
        const rect = element.getBoundingClientRect()
        const bounds = list.getBoundingClientRect()
        const style = getComputedStyle(element)
        const expansion =
          style.outlineStyle === 'none' ? 0 : Math.max(0, Number.parseFloat(style.outlineWidth) + Number.parseFloat(style.outlineOffset))
        return {
          x: rect.x,
          width: rect.width,
          leftOverflow: bounds.left - rect.left,
          rightOverflow: rect.right - bounds.right,
          contentOverflow: list.scrollWidth - list.clientWidth,
          scrollLeft: viewport.scrollLeft,
          focusRingClipping: viewport.getBoundingClientRect().top - (rect.top - expansion),
        }
      })
      expect(geometry.leftOverflow, state).toBeLessThanOrEqual(0.5)
      expect(geometry.rightOverflow, state).toBeLessThanOrEqual(0.5)
      expect(geometry.contentOverflow, state).toBeLessThanOrEqual(1)
      expect(geometry.scrollLeft, state).toBe(0)
      expect(geometry.focusRingClipping, state).toBeLessThanOrEqual(0)
      expect(geometry.x, state).toBeCloseTo(original.x, 0)
      expect(geometry.width, state).toBeCloseTo(original.width, 0)
    }
  })
}
