import { expect } from '@playwright/test';
import { workspaceTest as test } from './workspace-fixture.ts';

test('the colour mode follows the device until a person chooses one, and the choice survives a reload', async ({ browser, workspace: f }) => {
  test.setTimeout(60000);
  const context = await browser.newContext({ colorScheme: 'dark' });
  const page = await context.newPage();
  await f.openAuthenticated(page);
  await f.whole(page);
  const background = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  const dark = await background();
  await context.close();
  const light = await browser.newContext({ colorScheme: 'light' });
  const lightPage = await light.newPage();
  await f.openAuthenticated(lightPage);
  await f.whole(lightPage);
  const bright = await lightPage.evaluate(() => getComputedStyle(document.body).backgroundColor);
  expect(bright).not.toBe(dark);
  await lightPage.getByRole('button', { name: 'Settings' }).click();
  await lightPage.getByRole('button', { name: /^Colour mode/ }).click();
  await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'light');
  await lightPage.getByRole('button', { name: /^Colour mode/ }).click();
  await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'dark');
  await lightPage.reload();
  await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'dark');
  expect(await lightPage.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe(dark);
  await lightPage.getByRole('button', { name: 'Settings' }).click();
  await lightPage.getByRole('button', { name: /^Colour mode/ }).click();
  await expect(lightPage.locator('html')).not.toHaveAttribute('data-theme', /.+/);
  await light.close();
});

test('the specimen page shows either mode from its address and links to overlord when the board has seen it', async ({ browser, workspace: f }) => {
  test.setTimeout(60000);
  const context = await browser.newContext({ colorScheme: 'dark' });
  const page = await context.newPage();
  await f.openAuthenticated(page, '/agent-company/design/?theme=light', { 'ac.overlord': 'https://overlord.test' });
  const background = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  const light = await background();
  await page.goto(`${f.origin}/agent-company/design/?theme=dark`);
  expect(await background()).not.toBe(light);
  await expect(page.getByRole('link', { name: 'Overlord atlas' })).toHaveAttribute('href', 'https://overlord.test/design?theme=dark');
  await page.getByRole('link', { name: 'Post-its', exact: true }).click();
  expect(page.url()).toContain('theme=dark');
  await context.close();
});
