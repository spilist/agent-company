import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('saved boards and the conversation remain readable around a notice and the input of the conversation', async ({ page }, info) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const first = await f.say(page, 'First original conversation and its status');
    const second = await f.say(page, 'Second original conversation and its status');
    await page.getByRole('button', { name: 'Close conversation' }).click();
    await page.evaluate(([a, b]) => localStorage.setItem('ac.board.other', JSON.stringify({ [a]: { x: 0, y: 0 }, [b]: { x: 246, y: 0 } })), [first, second]);
    await page.reload(); await expect(page.getByRole('region', { name: 'Everything else zoomed in', exact: true })).toBeVisible();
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
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByLabel('Attach images', { exact: true }).setInputFiles({ name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') });
    await expect(page.getByRole('button', { name: 'Remove attached image' })).toBeVisible();
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    const message = page.getByRole('textbox', { name: 'Message', exact: true }); await message.fill('Unconfirmed input with attachment');
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    const notice = page.getByRole('status').filter({ hasText: 'no confirmed receipt' }); await expect(notice).toBeVisible();
    await expect.poll(async () => {
      const a = await pane.boundingBox(); const n = await notice.boundingBox(); const input = await pane.getByRole('form', { name: 'Message composer' }).boundingBox(); const body = await pane.locator('.pane-body').boundingBox();
      return !!a && !!n && !!input && !!body && a.height > 100 && n.y >= input.y && n.y + n.height <= input.y + input.height && body.height >= 30 && body.y + body.height <= input.y + 1 && Math.abs(a.y + a.height - (input.y + input.height)) <= 1 && a.y + a.height <= 600;
    }).toBe(true);
    await expect(pane.getByRole('region', { name: 'Conversation' }).getByText('First original conversation and its status', { exact: true })).toBeInViewport({ ratio: 1 });
    await message.focus(); await expect(message).toBeFocused();
    const retry = notice.getByRole('button', { name: 'Retry saved submission' });
    await expect(retry).toBeInViewport({ ratio: 1 });
    await expect(message).toBeInViewport({ ratio: 1 });
    const recovery = (await notice.boundingBox())!;
    expect(recovery.y + recovery.height).toBeLessThanOrEqual((await message.boundingBox())!.y);
    await retry.click({ trial: true });
    await page.screenshot({ path: info.outputPath('conversation-mobile-short.png') });
  } finally { await f.close(); }
});

test('long and prefix-sharing messages retain their meaningful content on the board', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const first = await f.say(page, `Start ${'alpha '.repeat(10)}CRITICAL RESTRICTION ${'omega '.repeat(15)}`);
    await f.zoom(page);
    const firstCard = page.locator(`[data-thread="${first}"]`);
    const summary = firstCard.locator('.summary'); await expect(summary).toContainText('CRITICAL RESTRICTION');
    const visibleTail = await summary.evaluate(el => { const node = el.firstChild; if (!node || !node.textContent) return false; const offset = node.textContent.indexOf('CRITICAL RESTRICTION'); if (offset < 0) return false; const range = document.createRange(); range.setStart(node, offset); range.setEnd(node, offset + 'CRITICAL RESTRICTION'.length); const r = range.getBoundingClientRect(); const box = el.getBoundingClientRect(); return r.height > 0 && r.top >= box.top && r.bottom <= box.bottom; });
    expect(visibleTail).toBe(true); await page.screenshot({ path: info.outputPath('long-message-card.png') });
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();
    const second = await f.say(page, 'Hello');
    await f.reply(page, 'Hello, this is a distinct new instruction');
    await f.zoom(page);
    await expect(page.locator(`[data-thread="${second}"] .summary`)).toContainText('Hello, this is a distinct new instruction');
  } finally { await f.close(); }
});

test('the pane and its controls stay reachable with eight saved attachments on a short viewport', async ({ page }, info) => {
  test.setTimeout(45000); const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const id = await f.say(page, 'Original short viewport message');
    await page.evaluate(thread => localStorage.setItem(`ac.compose.thread.${thread}`, JSON.stringify({ body: 'Saved draft', images: Array.from({ length: 8 }, (_, i) => ({ id: `fixture-${i}`, mime: 'image/png', size: 1 })) })), id);
    await page.reload(); await expect(page.getByRole('button', { name: 'Remove attached image' })).toHaveCount(8);
    await page.setViewportSize({ width: 390, height: 400 });
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    const body = pane.locator('.pane-body'); const dock = pane.getByRole('form', { name: 'Message composer' });
    await expect.poll(async () => {
      const p = await pane.boundingBox(); const b = await body.boundingBox(); const d = await dock.boundingBox();
      return !!p && !!b && !!d && b.height >= 30 && b.y >= p.y && b.y + b.height <= d.y + 1 && Math.abs(p.y + p.height - (d.y + d.height)) <= 1 && p.y + p.height <= 400;
    }).toBe(true);
    const inputStatus = pane.getByLabel('Latest input delivery'); await inputStatus.scrollIntoViewIfNeeded();
    const usable = await inputStatus.evaluate(el => { const r = el.getBoundingClientRect(); const hit = document.elementFromPoint(r.left + 4, r.top + r.height / 2); return r.height > 0 && !!hit && el.contains(hit); });
    expect(usable).toBe(true);
    await page.screenshot({ path: info.outputPath('eight-attachments-400.png') });
    const message = page.getByRole('textbox', { name: 'Message', exact: true }); await message.focus(); await expect(message).toBeFocused();
    const inputUsable = await message.evaluate(el => { const r = el.getBoundingClientRect(); const hit = document.elementFromPoint(r.left + 4, r.top + Math.min(10, r.height / 2)); return r.height > 0 && !!hit && (hit === el || el.contains(hit)); });
    expect(inputUsable).toBe(true); await page.screenshot({ path: info.outputPath('eight-attachments-input-focus.png') });
    await page.getByRole('button', { name: 'Close conversation' }).focus(); await expect(page.getByRole('button', { name: 'Close conversation' })).toBeFocused();
  } finally { await f.close(); }
});

test('a populated board compacts ordinary notes around saved positions without overlap', async ({ page }, info) => {
  test.setTimeout(45000); const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const first = await f.say(page, 'Saved first conversation');
    await page.getByRole('button', { name: 'Close conversation' }).click();
    for (let i = 2; i <= 8; i++) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Conversation ${i}`, session: null });
    await expect(page.locator('[data-thread]')).toHaveCount(8);
    await page.evaluate(id => localStorage.setItem('ac.board.other', JSON.stringify({ [id]: { x: 0, y: 0 } })), first);
    await page.reload(); await expect(page.getByRole('region', { name: 'Everything else zoomed in', exact: true })).toBeVisible(); await page.setViewportSize({ width: 1100, height: 900 });
    const cards = page.locator('[data-thread]'); await expect(cards).toHaveCount(8);
    await expect(page.locator(`[data-thread="${first}"]`)).toHaveAttribute('style', /left: 0px; top: 0px; height: 216px/);
    const geometry = await cards.evaluateAll(items => items.map(el => { const r=el.getBoundingClientRect(); return { x:r.x, y:r.y, right:r.right, bottom:r.bottom, height:r.height }; }));
    expect(geometry.some((a, i) => geometry.slice(i + 1).some(b => a.x < b.right && a.right > b.x && a.y < b.bottom && a.bottom > b.y))).toBe(false);
    expect(geometry.filter(item => item.height < 216).length).toBeGreaterThan(0);
    await page.screenshot({ path: info.outputPath('populated-desktop.png') });
  } finally { await f.close(); }
});
