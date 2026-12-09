import { defineConfig } from '@playwright/test';
export default defineConfig({
  testDir: './tests', outputDir: '../target/web-test-results', fullyParallel: true, workers: process.env.CI ? 4 : undefined,
  use: { browserName: 'chromium', headless: true },
  reporter: 'list',
});
