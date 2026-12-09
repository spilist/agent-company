import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('the colour mode follows the device until a person chooses one, and the choice survives a reload', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start();
    const context = await browser.newContext({ colorScheme: 'dark' });
    const page = await context.newPage();
    await f.connect(page);
    const background = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor);
    const dark = await background();
    await context.close();
    const light = await browser.newContext({ colorScheme: 'light' });
    const lightPage = await light.newPage();
    await f.connect(lightPage);
    const bright = await lightPage.evaluate(() => getComputedStyle(document.body).backgroundColor);
    expect(bright).not.toBe(dark);
    await lightPage.getByRole('button', { name: /^Colour mode/ }).click();
    await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'light');
    await lightPage.getByRole('button', { name: /^Colour mode/ }).click();
    await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'dark');
    await lightPage.reload();
    await expect(lightPage.locator('html')).toHaveAttribute('data-theme', 'dark');
    expect(await lightPage.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe(dark);
    await lightPage.getByRole('button', { name: /^Colour mode/ }).click();
    await expect(lightPage.locator('html')).not.toHaveAttribute('data-theme', /.+/);
    await light.close();
  } finally { await f.stop(); }
});
