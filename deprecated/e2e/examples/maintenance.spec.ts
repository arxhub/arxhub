import { expect, test } from '@playwright/test'

for (const frame of ['desktop', 'mobile'] as const) {
  test(`maintenance: ${frame} uses standard actions and centered essential badge`, async ({ page }) => {
    await page.setViewportSize(frame === 'desktop' ? { width: 1440, height: 900 } : { width: 412, height: 840 })
    await page.goto(`/iframe.html?id=plugin-maintenance-${frame}--plugins&viewMode=story`)
    const essential = page.locator('li').filter({ has: page.getByTestId('plugin-switch-Shell') })
    const badge = essential.getByText('обязательный', { exact: true })
    await expect(badge).toBeVisible()
    const geometry = await essential.evaluate((node) => {
      const badge = node.querySelector('.badge')!.getBoundingClientRect()
      const name = node.querySelector('.name')!.getBoundingClientRect()
      const row = node.querySelector('.row')!.getBoundingClientRect()
      return { centerDelta: Math.abs(badge.y + badge.height / 2 - name.y - name.height / 2), rowHeight: row.height }
    })
    expect(geometry.centerDelta).toBeLessThanOrEqual(1)
    expect(geometry.rowHeight).toBe(frame === 'desktop' ? 28 : 48)
    const restart = page.getByRole('button', { name: 'Перезапустить в режиме обслуживания', exact: true })
    const buttonHeight = (await restart.boundingBox())!.height
    expect(buttonHeight).toBe(frame === 'desktop' ? 32 : 48)
    console.log(JSON.stringify({ frame, ...geometry, buttonHeight }))
    await page.screenshot({ path: `/tmp/arxhub-maintenance-${frame}-plugins.png`, fullPage: true })
    await restart.click()
    const confirmation = page.getByRole('dialog', { name: 'Перезапустить в режиме обслуживания', exact: true })
    await expect(confirmation).toBeVisible()
    await confirmation.getByRole('button', { name: 'Отмена', exact: true }).click()
    await expect(confirmation).not.toBeVisible()
    await expect(restart).toBeVisible()
  })

  test(`maintenance: ${frame} distinguishes configured off from inactive until restart`, async ({ page }) => {
    await page.setViewportSize(frame === 'desktop' ? { width: 1440, height: 900 } : { width: 412, height: 840 })
    await page.goto(`/iframe.html?id=plugin-maintenance-${frame}--recovery&viewMode=story`)
    const sync = page.locator('li').filter({ has: page.getByTestId('plugin-switch-Sync') })
    const toggle = page.getByTestId('plugin-switch-Sync')
    await expect(toggle).toBeVisible()
    await expect(sync.getByText('не работает', { exact: true })).toHaveCount(0)
    await page.screenshot({ path: `/tmp/arxhub-maintenance-${frame}-recovery.png`, fullPage: true })
    await toggle.click()
    await expect(sync.getByText('не работает', { exact: true })).toBeVisible()
    await expect(page.getByRole('status')).toContainText('Изменения плагинов применятся при следующем запуске.')
    await toggle.click()
    await expect(sync.getByText('не работает', { exact: true })).toHaveCount(0)
    await expect(page.getByTestId('plugin-switch-Shell')).toHaveAttribute('data-disabled', '')
  })
}
