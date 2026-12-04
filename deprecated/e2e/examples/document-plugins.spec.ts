import { expect, type Page, test } from '@playwright/test'

type Story = { id: string; title: string; tags: string[] }

async function openStory(page: Page, plugin: string, frame: string, state = 'populated') {
  const response = await page.request.get('/index.json')
  expect(response.ok()).toBe(true)
  const index = (await response.json()) as { entries: Record<string, Story> }
  const story = Object.values(index.entries).find(
    (entry) => entry.tags.includes(`plugin:${plugin}`) && entry.title.startsWith(`${frame}/`) && entry.id.endsWith(`--${state}`),
  )
  if (!story) throw new Error(`Missing ${frame} ${plugin} ${state} story`)
  await page.setViewportSize(frame === 'Mobile' ? { width: 412, height: 840 } : { width: 1440, height: 1000 })
  await page.goto(`/iframe.html?id=${encodeURIComponent(story.id)}&viewMode=story`)
  await expect(page.locator('.example-frame')).toBeVisible()
}

for (const frame of ['Desktop', 'Mobile']) {
  test(`documents: ${frame} rename uses the frame surface and supports keyboard cancellation`, async ({ page }) => {
    await openStory(page, 'documents', frame, 'rename')
    const dialog = page.getByRole('dialog', { name: 'Переименовать' })
    await expect(dialog).toBeVisible()
    await expect(dialog).toHaveClass(frame === 'Desktop' ? /dialog-content/ : /sheet/)
    if (frame === 'Desktop') {
      await expect(page.locator('.sheet')).toHaveCount(0)
      const box = await dialog.boundingBox()
      if (!box) throw new Error('Rename dialog has no visible bounds')
      expect(Math.abs(box.y + box.height / 2 - 500)).toBeLessThan(2)
    }
    const field = page.getByTestId('rename-document-field')
    await expect(field).toBeFocused()
    await field.fill(' ')
    await expect(page.getByTestId('rename-document-confirm')).toBeDisabled()
    await field.press('Enter')
    await expect(dialog).toBeVisible()
    await field.fill('Не сохранять')
    await field.press('Escape')
    await expect(dialog).not.toBeVisible()
    await page.getByRole('button', { name: 'Переименовать документ', exact: true }).click()
    await expect(field).toHaveValue('План на неделю')
    await field.fill('Обновлённый план')
    await field.press('Enter')
    await expect(dialog).not.toBeVisible()
    await expect(page.getByText('Документы/Обновлённый план.arx', { exact: true })).toBeVisible()
  })

  for (const plugin of ['codemirror', 'editor']) {
    test(`${plugin}: ${frame} uses a real editable buffer and undo history`, async ({ page }) => {
      await openStory(page, plugin, frame)
      const editor = page.locator(plugin === 'codemirror' ? '.cm-content[contenteditable=true]' : '.ProseMirror[contenteditable=true]')
      await expect(editor).toBeVisible({ timeout: 15000 })
      await editor.click()
      await page.keyboard.insertText(' Проверка буфера ')
      await expect(editor).toContainText('Проверка буфера')
      await editor.press('ControlOrMeta+z')
      await expect(editor).not.toContainText('Проверка буфера')
    })
  }

  test(`sheets: ${frame} recalculates a formula after editing a real cell`, async ({ page }) => {
    await openStory(page, 'sheets', frame)
    const quantity = page.getByRole('gridcell', { name: 'B2', exact: true })
    await expect(quantity).toHaveText('3', { timeout: 15000 })
    await quantity.click()
    const formula = page.getByRole('textbox', { name: 'Значение или формула ячейки', exact: true })
    await formula.fill('4')
    await formula.press('Enter')
    await expect(quantity).toHaveText('4')
    await expect(page.getByRole('gridcell', { name: 'D2', exact: true })).toHaveText('1000', { timeout: 15000 })
  })

  test(`preview: ${frame} renders actual PDF text pixels`, async ({ page }) => {
    await openStory(page, 'preview', frame, 'pdf')
    const canvas = page.locator('canvas.pdf-canvas').first()
    await expect(canvas).toBeVisible({ timeout: 20000 })
    await expect
      .poll(
        () =>
          canvas.evaluate((element) => {
            const pixels = element.getContext('2d')?.getImageData(0, 0, element.width, element.height).data
            if (!pixels) return 0
            let dark = 0
            for (let i = 0; i < pixels.length; i += 4)
              if (pixels[i + 3] > 0 && pixels[i] < 200 && pixels[i + 1] < 200 && pixels[i + 2] < 200) dark++
            return dark
          }),
        { timeout: 15000 },
      )
      .toBeGreaterThan(100)
  })
}
