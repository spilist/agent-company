import { test, expect } from '@playwright/test';
import { started, open, pane, message, shot } from './comment-fixture.ts';

test('phone conversation stays usable while typing locally and the workspace updates', async ({ browser }, info) => {
  test.setTimeout(60000);
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage(); const f = await started(page, ['Alpha plan']);
  try {
    await open(page, 'Alpha plan'); await message(page).tap();
    await expect(message(page)).toBeFocused();
    await expect(message(page)).toHaveAttribute('inputmode', 'none');
    await expect(pane(page).getByRole('group', { name: 'Virtual keyboard' })).toBeVisible();
    await message(page).fill('First line\nSecond line\nThird line\nFourth line');
    const grown = (await message(page).boundingBox())!.height;
    expect(grown).toBeGreaterThan(60);
    await message(page).evaluate((e: HTMLTextAreaElement) => e.setSelectionRange(5, 5));
    await f.apply('fixture-codex', { operation: 'comment', thread: f.show().comments[0].thread, body: 'A reply while typing.' });
    await expect(pane(page)).toContainText('A reply while typing.', { timeout: 15000 });
    await expect(message(page)).toBeFocused();
    expect(await message(page).evaluate((e: HTMLTextAreaElement) => e.selectionStart)).toBe(5);
    await message(page).fill('Short');
    await expect.poll(async () => (await message(page).boundingBox())!.height).toBeLessThan(grown);
    await pane(page).getByRole('button', { name: 'Toggle virtual keyboard' }).tap();
    await page.setViewportSize({ width: 390, height: 544 });
    const body = await pane(page).locator('.pane-body').boundingBox(); const field = await message(page).boundingBox();
    expect(body!.height).toBeGreaterThan(200); expect(field!.y + field!.height).toBeLessThanOrEqual(544);
    await shot(page, info, 'after-reduced-viewport');
    await page.setViewportSize({ width: 390, height: 844 });
    await shot(page, info, 'after-390-focused');
    await pane(page).getByRole('button', { name: 'Toggle virtual keyboard' }).tap();
    const keyboard = pane(page).getByRole('group', { name: 'Virtual keyboard' }); await expect(keyboard).toBeVisible();
    const lastRow = await keyboard.locator('.vkb-bottom').boundingBox(); const paneBox = await pane(page).boundingBox();
    expect(paneBox!.y + paneBox!.height - (lastRow!.y + lastRow!.height)).toBeLessThanOrEqual(20);
    await pane(page).getByRole('button', { name: 'Toggle virtual keyboard' }).tap();
    await expect(pane(page).getByRole('button', { name: 'Knowledge' })).toBeVisible();
    const draft = 'A long line that wraps on a smaller screen. '.repeat(6) + '\nA restored second line.';
    await message(page).fill(draft);
    const wideHeight = (await message(page).boundingBox())!.height;
    await page.reload();
    await expect(message(page)).toHaveValue(draft);
    await expect.poll(async () => (await message(page).boundingBox())!.height).toBeGreaterThan(44);
    await message(page).fill('A line that wraps when the viewport becomes narrower than before.');
    const beforeWidthChange = (await message(page).boundingBox())!.height;
    await page.setViewportSize({ width: 280, height: 844 });
    await expect.poll(async () => (await message(page).boundingBox())!.height).toBeGreaterThan(beforeWidthChange);
    expect(wideHeight).toBeGreaterThan(44);
  } finally { await context.close(); await f.close(); }
});
