import { defineConfig } from '@playwright/test'

export default defineConfig({
  testDir: './examples',
  fullyParallel: true,
  workers: 2,
  use: { baseURL: 'http://127.0.0.1:6006', viewport: { width: 1440, height: 1000 }, trace: 'retain-on-failure' },
  webServer: {
    command: 'pnpm --filter @arxhub/examples dev',
    url: 'http://127.0.0.1:6006',
    reuseExistingServer: !process.env.CI,
  },
})
