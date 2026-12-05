import { defineConfig } from '@playwright/test';
export default defineConfig({
  testDir: './tests', outputDir: '../target/web-test-results', fullyParallel: true,
  use: { browserName: 'chromium', headless: true },
  reporter: 'list',
});
