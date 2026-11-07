import { expect, test } from '@playwright/test'

const plugins = [
  'ai-workspace',
  'budget',
  'codemirror',
  'diff',
  'documents',
  'editor',
  'explorer',
  'keystore',
  'logger',
  'maintenance',
  'panels',
  'preview',
  'protection',
  'publish',
  'search',
  'settings',
  'sheets',
  'shell',
  'sync',
  'theme',
]
type Story = { id: string; title: string; type: string; tags: string[] }

for (const plugin of plugins) {
  for (const frame of ['Desktop', 'Mobile']) {
    test(`${plugin}: ${frame} stories render without application services`, async ({ page, request }, testInfo) => {
      test.setTimeout(120_000)
      const response = await request.get('/index.json')
      expect(response.ok()).toBe(true)
      const index = (await response.json()) as { entries: Record<string, Story> }
      const stories = Object.values(index.entries).filter(
        (entry) => entry.type === 'story' && entry.tags.includes(`plugin:${plugin}`) && entry.title.startsWith(`${frame}/`),
      )
      expect(stories.length, `Missing ${frame} stories for ${plugin}`).toBeGreaterThan(0)
      await page.setViewportSize(frame === 'Mobile' ? { width: 412, height: 840 } : { width: 1440, height: 1000 })
      const errors: string[] = []
      const forbiddenRequests: string[] = []
      page.on('pageerror', (error) => errors.push(error.message))
      page.on('console', (message) => {
        if (message.type() === 'error' || /injection .* not found|Unhandled error/.test(message.text())) errors.push(message.text())
      })
      await page.route('**/*', async (route) => {
        const url = new URL(route.request().url())
        if (['http:', 'https:'].includes(url.protocol) && (url.origin !== 'http://127.0.0.1:6006' || url.pathname.startsWith('/api/'))) {
          forbiddenRequests.push(url.href)
          await route.abort()
        } else await route.continue()
      })
      for (const story of stories) {
        await test.step(story.id, async () => {
          await page.goto(`/iframe.html?id=${story.id}&viewMode=story`)
          await expect(page.locator('#storybook-root .example-frame')).toBeVisible()
          await expect(page.locator('#storybook-root .example-frame > :visible, [role=dialog]:visible').first()).toBeVisible()
          await page.evaluate(() => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))))
          await expect(page.locator('.sb-errordisplay')).not.toBeVisible()
          expect(errors, story.id).toEqual([])
          expect(forbiddenRequests, story.id).toEqual([])
        })
      }
      await testInfo.attach('covered-stories', {
        body: JSON.stringify(
          stories.map(({ id }) => id),
          null,
          2,
        ),
        contentType: 'application/json',
      })
    })
  }
}
