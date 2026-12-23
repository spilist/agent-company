import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('a populated board compacts ordinary notes around saved positions without overlap', async ({ page }) => {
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
    await f.apply('commander', { operation: 'comment', thread: first, body: 'Saved first conversation, now changed' });
    await expect(page.locator(`[data-thread="${first}"] .summary`)).toContainText('Saved first conversation, now changed');
  } finally { await f.close(); }
});
