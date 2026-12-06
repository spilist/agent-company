import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('saved boards and the conversation remain readable around a changing dock', async ({ page }, info) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const first = await f.say(page, 'First original conversation and its status');
    await page.getByRole('button', { name: 'New post-it ＋', exact: true }).click();
    const second = await f.say(page, 'Second original conversation and its status');
    await page.getByRole('button', { name: 'Close conversation' }).click();
    await page.evaluate(([a, b]) => localStorage.setItem('ac.board.main', JSON.stringify({ [a]: { x: 0, y: 0 }, [b]: { x: 246, y: 0 } })), [first, second]);
    await page.reload();
    const firstCard = page.locator(`[data-thread="${first}"]`); const secondCard = page.locator(`[data-thread="${second}"]`);
    await expect(firstCard).toHaveAttribute('style', /left: 0px; top: 0px/);
    await expect(secondCard).toHaveAttribute('style', /left: 246px; top: 0px/);
    const geometry = async () => {
      const a = await firstCard.boundingBox(); const b = await secondCard.boundingBox();
      expect(a).not.toBeNull(); expect(b).not.toBeNull();
      expect(a!.x + a!.width <= b!.x || b!.x + b!.width <= a!.x || a!.y + a!.height <= b!.y || b!.y + b!.height <= a!.y).toBe(true);
      for (const card of [firstCard, secondCard]) {
        const result = await card.evaluate(el => {
          const card = el.getBoundingClientRect(); const board = el.closest('.board')!.getBoundingClientRect();
          const title = el.querySelector('h3')!.getBoundingClientRect(); const status = el.querySelector('[aria-label="Latest input delivery"]')!.getBoundingClientRect();
          return card.left >= board.left && card.right <= board.right && title.width > 0 && title.height > 0 && status.top >= card.top && status.bottom <= card.bottom;
        });
        expect(result).toBe(true);
      }
    };
    await page.setViewportSize({ width: 1100, height: 900 }); await geometry();
    await page.screenshot({ path: info.outputPath('working-desktop.png') });
    await page.setViewportSize({ width: 390, height: 600 }); await geometry();
    await firstCard.getByRole('button', { name: /^Open conversation:/ }).click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane.getByLabel('Latest input delivery')).toBeVisible();
    await page.getByLabel('Attach images', { exact: true }).setInputFiles({ name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') });
    await expect(page.getByRole('button', { name: 'Remove attached image' })).toBeVisible();
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    const message = page.getByRole('textbox', { name: 'Message', exact: true }); await message.fill('Unconfirmed input with attachment');
    await page.getByRole('button', { name: 'Send message', exact: true }).click();
    const notice = page.getByRole('status').filter({ hasText: 'no confirmed receipt' }); await expect(notice).toBeVisible();
    await expect.poll(async () => {
      const a = await pane.boundingBox(); const n = await notice.boundingBox(); const dock = await page.getByRole('form', { name: 'Message composer' }).boundingBox();
      return !!a && !!n && !!dock && a.height > 100 && a.y + a.height <= n.y && n.y + n.height <= dock.y;
    }).toBe(true);
    await message.focus(); await expect(message).toBeFocused();
    await pane.getByRole('region', { name: 'Conversation' }).getByText('First original conversation and its status', { exact: true }).scrollIntoViewIfNeeded();
    await expect(pane.getByRole('region', { name: 'Conversation' }).getByText('First original conversation and its status', { exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('conversation-mobile-short.png') });
  } finally { await f.close(); }
});
