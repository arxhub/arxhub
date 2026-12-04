import { expect, type Locator, type Page, test } from '@playwright/test'
import { REVIEW_API, type ReviewComment, type ReviewDraft } from '../../instances/examples/review/contract'
import { REVIEW_EVENTS } from '../../instances/examples/review/events'

async function mockReview(page: Page) {
  const comments: ReviewComment[] = []
  const captures: ReviewDraft[] = []
  let failNextSave = false
  await page.route(`**${REVIEW_API}**`, async (route) => {
    const request = route.request()
    const path = new URL(request.url()).pathname
    if (request.method() === 'GET') {
      if (path.endsWith('/screenshot')) {
        await route.fulfill({ contentType: 'image/png', body: Buffer.from(captures[0].screenshot.split(',')[1], 'base64') })
      } else await route.fulfill({ json: comments })
      return
    }
    if (request.method() === 'POST') {
      const draft = request.postDataJSON() as ReviewDraft
      captures.push(draft)
      if (failNextSave) {
        failNextSave = false
        await route.fulfill({ status: 500, json: { error: 'Test store unavailable' } })
        return
      }
      const id = '9d60b5b7-b231-40a8-8a28-2655ee001234'
      const now = new Date().toISOString()
      const comment: ReviewComment = { ...draft, id, status: 'open', createdAt: now, updatedAt: now, screenshot: `screenshots/${id}.png` }
      comments.push(comment)
      await route.fulfill({ status: 201, json: comment })
      return
    }
    if (request.method() === 'PATCH') {
      const comment = comments.find((item) => path.endsWith(`/${item.id}`))
      if (!comment) throw new Error('Unexpected review status request')
      comment.status = request.postDataJSON().status
      await route.fulfill({ json: comment })
      return
    }
    await route.fulfill({ status: 405, json: { error: 'Unexpected test request' } })
  })
  return {
    comments,
    captures,
    failSave: () => {
      failNextSave = true
    },
  }
}

async function expectMarker(marker: Locator, target: Locator) {
  await expect(marker).toBeVisible()
  await expect
    .poll(async () => {
      const actual = await marker.boundingBox()
      const expected = await target.boundingBox()
      return !!actual && !!expected && (['x', 'y', 'width', 'height'] as const).every((axis) => Math.abs(actual[axis] - expected[axis]) < 1)
    })
    .toBe(true)
}

test('review captures the live form, survives reload, and changes status', async ({ page }, testInfo) => {
  const store = await mockReview(page)
  await page.goto('/?path=/story/layouts-directory--desktop-light')
  const preview = page.frameLocator('#storybook-preview-iframe')
  await preview.getByRole('button', { name: /Работа/ }).click()
  await preview.getByRole('button', { name: 'Редактировать', exact: true }).click()
  const name = preview.getByRole('textbox', { name: 'Название', exact: true })
  await name.fill('Живой несохранённый текст')
  await page.getByRole('tab', { name: 'Комментарии', exact: true }).click()
  await page.getByRole('button', { name: 'Выбрать элемент', exact: true }).click()
  const marker = preview.locator('[data-arxhub-review-marker]')
  await name.hover()
  await expectMarker(marker, name)
  await name.click()
  const panel = page.getByRole('region', { name: 'Комментарии', exact: true })
  await panel.getByRole('textbox', { name: 'Замечание', exact: true }).fill('Сделать название заметнее')
  await expectMarker(marker, name)
  await page.setViewportSize({ width: 1280, height: 1000 })
  await expectMarker(marker, name)
  await panel.getByRole('button', { name: 'Сохранить комментарий', exact: true }).click()
  await expect(panel.locator('article').getByText('Сделать название заметнее', { exact: true })).toBeVisible()
  await expect(name).toHaveValue('Живой несохранённый текст')
  expect(store.captures).toHaveLength(1)
  const capture = store.captures[0]
  expect(capture).toMatchObject({ storyId: 'layouts-directory--desktop-light', frame: 'desktop', theme: 'default', anchor: { tag: 'input' } })
  expect(capture.anchor.rect.width).toBeGreaterThan(0)
  const screenshot = Buffer.from(capture.screenshot.split(',')[1], 'base64')
  expect(screenshot.subarray(0, 8)).toEqual(Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]))
  expect(screenshot.readUInt32BE(16)).toBe(capture.viewport.width)
  expect(screenshot.readUInt32BE(20)).toBe(capture.viewport.height)
  await testInfo.attach('review-live-edited-input', { body: screenshot, contentType: 'image/png' })

  await page.reload()
  await page.getByRole('tab', { name: 'Комментарии', exact: true }).click()
  await expect(panel.locator('article').getByText('Сделать название заметнее', { exact: true })).toBeVisible()
  for (const [action, status] of [
    ['Отметить исправленным', 'Исправлен'],
    ['Закрыть комментарий', 'Закрыт'],
    ['Открыть снова', 'Открыт'],
  ]) {
    await panel.getByRole('button', { name: action, exact: true }).click()
    await expect(panel.getByText(status, { exact: true })).toBeVisible()
  }
  expect(store.comments[0].status).toBe('open')
})

test('selection intercepts actions; failed saves preserve the draft for retry', async ({ page }) => {
  const store = await mockReview(page)
  await page.goto('/?path=/story/layouts-directory--desktop-light')
  const preview = page.frameLocator('#storybook-preview-iframe')
  const panel = page.getByRole('region', { name: 'Комментарии', exact: true })
  await page.getByRole('tab', { name: 'Комментарии', exact: true }).click()
  await expect(preview.locator('textarea, .review-trigger, .review-panel')).toHaveCount(0)
  await panel.getByRole('button', { name: 'Выбрать элемент', exact: true }).click()
  await preview.getByRole('button', { name: /Работа/ }).click()
  await expect(preview.getByRole('heading', { name: 'Работа', exact: true })).toHaveCount(0)
  const comment = panel.getByRole('textbox', { name: 'Замечание', exact: true })
  await comment.fill('Черновик должен сохраниться')
  store.failSave()
  await panel.getByRole('button', { name: 'Сохранить комментарий', exact: true }).click()
  await expect(panel.getByRole('alert')).toContainText('Test store unavailable')
  await expect(comment).toHaveValue('Черновик должен сохраниться')
  await panel.getByRole('button', { name: 'Сохранить комментарий', exact: true }).click()
  await expect(panel.locator('article').getByText('Черновик должен сохраниться', { exact: true })).toBeVisible()
  expect(store.comments).toHaveLength(1)
  await panel.getByRole('button', { name: 'Выбрать элемент', exact: true }).click()
  await preview.locator('body').press('Escape')
  await expect(panel).toBeVisible()
  await panel.getByRole('button', { name: 'Выбрать элемент', exact: true }).click()
  await page.getByRole('button', { name: 'Hide addon panel', exact: true }).click()
  await expect(preview.locator('html')).not.toHaveAttribute('data-arxhub-review-selecting', '')
  await preview.getByRole('button', { name: /Работа/ }).click()
  await expect(preview.getByRole('heading', { name: 'Работа', exact: true })).toBeVisible()
})

test('switching stories discards a pending capture and the old draft', async ({ page }) => {
  const store = await mockReview(page)
  await page.goto('/?path=/story/layouts-directory--desktop-light')
  const preview = page.frameLocator('#storybook-preview-iframe')
  const panel = page.getByRole('region', { name: 'Комментарии', exact: true })
  await page.getByRole('tab', { name: 'Комментарии', exact: true }).click()
  await panel.getByRole('button', { name: 'Выбрать элемент', exact: true }).click()
  await preview.getByRole('button', { name: /Работа/ }).click()
  await panel.getByRole('textbox', { name: 'Замечание', exact: true }).fill('Замечание к прежнему примеру')
  await preview.locator('html').evaluate(() => {
    const state = window as Window & { reviewCaptureHeld?: boolean; releaseReviewCapture?: () => void }
    const decode = HTMLImageElement.prototype.decode
    HTMLImageElement.prototype.decode = async function () {
      await decode.call(this)
      await new Promise<void>((resolve) => {
        state.releaseReviewCapture = resolve
        state.reviewCaptureHeld = true
      })
    }
  })
  await panel.getByRole('button', { name: 'Сохранить комментарий', exact: true }).click()
  await expect
    .poll(() => preview.locator('html').evaluate(() => (window as Window & { reviewCaptureHeld?: boolean }).reviewCaptureHeld))
    .toBe(true)
  for (const id of ['mobile-макеты', 'mobile-макеты-список-и-детали']) {
    const folder = page.locator(`[id="${id}"]`)
    if ((await folder.getAttribute('aria-expanded')) === 'false') await folder.click()
  }
  await page.locator('a[href="/?path=/story/layouts-directory--mobile-light"]').click()
  await expect(preview.locator('.example-frame')).toHaveClass('example-frame mobile')
  await preview.locator('html').evaluate(() => (window as Window & { releaseReviewCapture?: () => void }).releaseReviewCapture?.())
  await expect(panel.getByRole('textbox', { name: 'Замечание', exact: true })).toHaveCount(0)
  await expect(panel.getByText('Замечание к прежнему примеру', { exact: true })).toHaveCount(0)
  await expect(panel.getByRole('button', { name: 'Выбрать элемент', exact: true })).toBeEnabled()
  expect(store.captures).toHaveLength(0)
})

test('Escape clears hovered and selected elements while preserving the comment draft', async ({ page }) => {
  await mockReview(page)
  await page.goto('/?path=/story/layouts-directory--desktop-light')
  const preview = page.frameLocator('#storybook-preview-iframe')
  const panel = page.getByRole('region', { name: 'Комментарии', exact: true })
  const marker = preview.locator('[data-arxhub-review-marker]')
  const target = preview.getByRole('textbox', { name: 'Найти коллекцию', exact: true })
  const select = panel.getByRole('button', { name: 'Выбрать элемент', exact: true })
  await page.getByRole('tab', { name: 'Комментарии', exact: true }).click()
  await select.click()
  await target.hover()
  await expectMarker(marker, target)
  await preview.locator('body').press('Escape')
  await expect(marker).toHaveCount(0)
  await expect(preview.locator('html')).not.toHaveAttribute('data-arxhub-review-selecting', '')

  await select.click()
  await target.click()
  const draft = panel.getByRole('textbox', { name: 'Замечание', exact: true })
  await draft.fill('Сохранить текст при отмене выбора')
  await expectMarker(marker, target)
  await draft.press('Escape')
  await expect(marker).toHaveCount(0)
  await expect(draft).toHaveValue('Сохранить текст при отмене выбора')
  await expect(panel.getByRole('button', { name: 'Сохранить комментарий', exact: true })).toBeDisabled()

  await select.click()
  await target.click()
  await expect(draft).toHaveValue('Сохранить текст при отмене выбора')
  await expectMarker(marker, target)
  await preview.locator('body').press('Escape')
  await expect(marker).toHaveCount(0)
  await expect(draft).toHaveValue('Сохранить текст при отмене выбора')
  await expect(panel.getByRole('button', { name: 'Сохранить комментарий', exact: true })).toBeDisabled()
})

test('a cancellation echo does not discard the pending initial comment list', async ({ page }) => {
  await mockReview(page)
  let release = () => {}
  let pending = false
  const response = new Promise<void>((resolve) => {
    release = resolve
  })
  await page.route(`**${REVIEW_API}`, async (route) => {
    pending = true
    await response
    await route.fallback()
  })
  await page.goto('/?path=/story/layouts-directory--desktop-light')
  const preview = page.frameLocator('#storybook-preview-iframe')
  await expect(preview.getByRole('heading', { name: 'Коллекции', exact: true })).toBeVisible()
  await page.getByRole('tab', { name: 'Комментарии', exact: true }).click()
  await expect.poll(() => pending).toBe(true)
  await preview.locator('html').evaluate((event) => {
    const state = window as Window & { __STORYBOOK_ADDONS_CHANNEL__: { emit: (event: string, data: unknown) => void } }
    state.__STORYBOOK_ADDONS_CHANNEL__.emit(event, { storyId: 'layouts-directory--desktop-light' })
  }, REVIEW_EVENTS.cancelled)
  release()
  await expect(page.getByRole('button', { name: 'Выбрать элемент', exact: true })).toBeEnabled()
})
