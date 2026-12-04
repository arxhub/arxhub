import { expect } from '@playwright/test'

export async function ready(page) {
  await expect(page.locator('#message')).toHaveCount(0, { timeout: 20_000 })
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))))
}

export const focused = (page) => expect(page.locator('input:focus')).toHaveCount(1)

function settingsClick(page, touch, desktop, mobile) {
  return touch ? page.touchscreen.tap(...mobile) : page.mouse.click(...desktop)
}

export async function openSettings(page, touch = false) {
  if (touch) {
    const {width, height} = page.viewportSize()
    await page.touchscreen.tap(width - 24, height - 24)
    await ready(page)
    await page.touchscreen.tap(width / 2, height - 112)
  } else await page.mouse.click(20, 92)
  await ready(page)
}

export async function selectSettings(page, section, touch = false) {
  const index = ['appearance', 'data', 'plugins', 'hotkeys', 'about', 'language'].indexOf(section === 'attachments' ? 'data' : section)
  if (index < 0) throw new Error(`Unknown settings section: ${section}`)
  await settingsClick(page, touch, [120, 76 + index * 60], [150, 36 + index * 72])
  await ready(page)
  if (section === 'attachments') {
    await settingsClick(page, touch, [446, 56], [120, 129])
    await ready(page)
  }
}

export async function documents(page, touch = false) {
  await settingsClick(page, touch, [20, 20], [100, 812])
  await ready(page)
}

export async function settingsBack(page, touch = false) {
  await settingsClick(page, touch, [309, 20], [32, page.viewportSize().height - 108])
  await ready(page)
}

export async function openUIKit(page, touch = false) {
  await settingsClick(page, touch, [444, 134], [195, 108])
  await ready(page)
}

export const sheetsPreference = (page) => page.evaluate(() => localStorage.getItem('arxhub.device.sheets-enabled'))

export async function toggleSheets(page, touch = false) {
  await settingsClick(page, touch, [380, 80], [35, 48])
  await ready(page)
}

export async function toggleSheetsSetting(page, touch = false) {
  await openSettings(page, touch)
  await selectSettings(page, 'plugins', touch)
  await toggleSheets(page, touch)
  await documents(page, touch)
}

export const attachmentLimit = (page) => page.evaluate(() => localStorage.getItem('arxhub.slint-demo.attachment-limit'))

export async function editAttachmentLimit(page, value, touch = false) {
  await settingsClick(page, touch, [404, 202], [110, 168]) // Automatic download.
  await ready(page)
  await settingsClick(page, touch, [834, 269], [242, 244]) // Bytes.
  await settingsClick(page, touch, [494, 269], [160, 244])
  await focused(page)
  await page.keyboard.press('Control+a')
  if (value === '') await page.keyboard.press('Backspace')
  else await page.keyboard.insertText(String(value))
  await ready(page)
}

export async function finishSettings(page, action, touch = false) {
  const { width, height } = page.viewportSize()
  await settingsClick(page, touch, [width - (action === 'save' ? 68 : 160), height - 24], [action === 'save' ? 330 : 237, height - 168])
  await ready(page)
}

export async function saveAttachmentLimit(page, limit, touch = false) {
  await editAttachmentLimit(page, limit, touch)
  await finishSettings(page, 'save', touch)
  await expect.poll(() => attachmentLimit(page)).toBe(String(limit))
}

export async function pixelAt(page, x, y) {
  const png = await page.screenshot({ clip: { x, y, width: 1, height: 1 } })
  return page.evaluate(async (data) => {
    const image = await createImageBitmap(new Blob([Uint8Array.from(data)], { type: 'image/png' }))
    const context = new OffscreenCanvas(1, 1).getContext('2d')
    context.drawImage(image, 0, 0)
    return [...context.getImageData(0, 0, 1, 1).data].slice(0, 3)
  }, [...png])
}

// A trusted copy can replace the ClipboardItem while Chromium is reading its MIME types.
export async function clipboardFormats(page) {
  let snapshot
  await expect(async () => {
    snapshot = await page.evaluate(async () => {
      const [item] = await navigator.clipboard.read()
      const types = item?.types ?? []
      const read = async type => types.includes(type) ? (await item.getType(type)).text() : ''
      const [text, html] = await Promise.all([read('text/plain'), read('text/html')])
      return {text, html, types}
    })
  }).toPass({timeout: 5000})
  return snapshot
}

export async function copyAt(page, x, y) {
  await page.mouse.click(x, y)
  await ready(page)
  if (!(await page.locator('input:focus').count())) return null
  await page.keyboard.press('Control+a')
  return page.evaluate(() => {
    const clipboardData = new DataTransfer()
    document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData, bubbles: true, cancelable: true }))
    return clipboardData.getData('text')
  })
}

// Slint's browser surface exposes a canvas and the focused text input.
export async function connect(page, profile, keep = false) {
  await page.mouse.click(265, 52) // Vault actions in the file-tree header
  await ready(page)
  await page.mouse.click(480, 320) // Connect a shared vault
  await ready(page)
  await page.mouse.click(520, 110) // Profile
  await focused(page)
  await page.keyboard.insertText(profile)
  if (keep) await page.mouse.click(316, 188) // Keep a local copy
  await page.mouse.click(550, 232) // Connect
  await ready(page)
}
