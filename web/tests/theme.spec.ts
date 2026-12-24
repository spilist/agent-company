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
  await lightPage.getByLabel('Colour mode').selectOption('light');
  await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'light');
  await lightPage.getByLabel('Colour mode').selectOption('dark');
  await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'dark');
  await lightPage.reload();
  await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'dark');
  expect(await lightPage.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe(dark);
  await lightPage.getByRole('button', { name: 'Settings' }).click();
  await lightPage.getByLabel('Colour mode').selectOption('system');
  await expect(lightPage.locator('html')).not.toHaveAttribute('data-theme', /.+/);
  await light.close();
});

test('a colour mode the browser refuses to store stays chosen after Close and reopen, and says it is not kept', async ({ browser, workspace: f }) => {
  const page = await browser.newPage({ colorScheme: 'light' });
  await page.addInitScript(() => { const set = Storage.prototype.setItem; Storage.prototype.setItem = function(key, value) { if (key === 'ac.theme') throw new Error('full'); set.call(this, key, value); }; });
  await f.openAuthenticated(page);
  const gear = page.getByRole('button', { name: 'Settings', exact: true }), mode = page.getByLabel('Colour mode'), said = page.getByText('Not kept: lasts until this page closes.');
  await gear.click();
  await expect(said).toHaveCount(0);
  await mode.selectOption('dark');
  await expect(said).toBeVisible();
  await page.getByRole('button', { name: 'Close', exact: true }).click();
  await gear.click();
  await expect(mode).toHaveValue('dark');
  await expect(said).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.close();
});

test('the specimen page shows either mode from its address and links to overlord when the board has seen it', async ({ browser, workspace: f }) => {
  test.setTimeout(60000);
  const context = await browser.newContext({ colorScheme: 'dark' });
  const page = await context.newPage();
  await f.openAuthenticated(page, '/agent-company/design/?theme=light', { 'ac.overlord': 'https://overlord.test' });
  const background = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  const light = await background();
  await page.goto(`${f.origin}/agent-company/design`);
  await expect(page.getByRole('link', { name: 'Overlord atlas' })).toBeVisible();
  await page.goto(`${f.origin}/agent-company/design/?theme=dark`);
  expect(await background()).not.toBe(light);
  await expect(page.getByRole('link', { name: 'Overlord atlas' })).toHaveAttribute('href', 'https://overlord.test/design?theme=dark');
  await page.getByRole('link', { name: 'Post-its', exact: true }).click();
  expect(page.url()).toContain('theme=dark');
  await page.goto(`${f.origin}/agent-company/?links`);
  await page.getByRole('link', { name: 'Design atlas', exact: true }).click();
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByText('You must look', { exact: false })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await context.close();
});

test('phone entry paints the saved mode before hydration and yields to the first editable view', async ({ browser, workspace: f }) => {
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true, colorScheme: 'light' });
  const start = Promise.withResolvers<void>();
  const state = Promise.withResolvers<void>();
  try {
    await page.route('**/entry/start.*.js', async route => { await start.promise; await route.continue(); });
    await page.route('**/api/state', async route => { await state.promise; await route.continue(); });
    const theme = page.waitForResponse(/\/theme-init\.[^/]+\.js$/);
    const first = page.waitForRequest('**/api/state');
    const navigation = f.openAuthenticated(page, '/agent-company/', { 'ac.theme': 'dark' });
    const status = page.getByText('Opening workspace…');
    await expect(status).toBeVisible();
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    expect((await theme).headers()['cache-control']).toContain('immutable');
    start.resolve();
    await navigation;
    expect((await first).headers()['ac-view']).toBe('first');
    await expect(status).toBeVisible();
    state.resolve();
    const input = page.getByLabel('New request', { exact: true }).and(page.locator('textarea'));
    await input.fill('한');
    await expect(input).toHaveValue('한');
    await expect(status).toHaveCount(0);
  } finally { start.resolve(); state.resolve(); await page.close(); }
});
