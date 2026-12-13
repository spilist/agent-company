import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { message, open, pane, started } from './comment-fixture.ts';

test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

async function frames(page: Page) {
  await page.evaluate(() => new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
}

async function index(page: Page) {
  const close = page.getByRole('button', { name: 'Close conversation', exact: true });
  if (await close.isVisible()) await close.click();
  await page.getByRole('button', { name: 'Links', exact: true }).click();
  await page.getByText('Company index', { exact: true }).click();
  return page.getByRole('region', { name: 'Browser timings' });
}

test('foreground board and edit estimates include delayed work and survive a visit', async ({ page }, info) => {
  test.setTimeout(60000);
  const f = await started(page);
  try {
    await expect(await index(page)).toContainText('Board open · 0 samples');
    const reads: string[] = [];
    let delay = 0;
    await page.route('**/api/state', async route => {
      const view = route.request().headers()['ac-view'];
      reads.push(view);
      if (view === 'first' && delay) await new Promise(done => setTimeout(done, delay));
      await route.continue();
    });
    const root = f.origin + '/agent-company/';
    for (delay of [0, 800]) {
      await page.goto(root);
      await expect(page.locator('.first-read button')).toBeEnabled();
      await frames(page);
      expect([...new Set(reads)]).toEqual(['first']);
    }
    await f.whole(page);
    await f.zoom(page);
    await open(page, 'Alpha plan');
    const field = message(page);
    await field.press('a');
    await frames(page);
    await field.evaluate(el => el.addEventListener('input', () => requestAnimationFrame(() => {
      const until = performance.now() + 300;
      while (performance.now() < until) { /* Occupy the input task. */ }
    }), { once: true }));
    await field.press('b');
    await frames(page);
    await field.tap();
    const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
    await field.evaluate(el => {
      const editor = el as HTMLTextAreaElement;
      const original = editor.setRangeText;
      editor.setRangeText = new Proxy(original, { apply(target, receiver, args) {
        const until = performance.now() + 200;
        while (performance.now() < until) { /* Delay virtual preview. */ }
        editor.setRangeText = original;
        return Reflect.apply(target, receiver, args);
      } });
    });
    await keyboard.getByRole('button', { name: 'h', exact: true }).tap();
    await frames(page);
    await keyboard.getByRole('button', { name: /^Shift ·/ }).tap();
    await frames(page);
    await expect(field).toHaveValue('abh');
    await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
    const panel = await index(page);
    await expect(panel).toContainText('Board open · 2 samples');
    await expect(panel).toContainText('Comment edit · 3 samples');
    await panel.screenshot({ path: info.outputPath('timings.png') });
    await page.goto(root + '?links');
    await page.getByText('Company index', { exact: true }).click();
    await expect(panel).toContainText('Comment edit · 3 samples');
    const stored = await page.evaluate(() => JSON.parse(localStorage.getItem('ac.timings.commander')!));
    const { board, comment } = stored;
    expect(board).toHaveLength(2);
    expect(board[1][1]).toBeGreaterThanOrEqual(800);
    expect(comment[1][1]).toBeGreaterThanOrEqual(300);
    expect(comment[2][1]).toBeGreaterThanOrEqual(200);
    expect(Object.keys(stored)).toEqual(['board', 'comment']);
    for (const row of [...board, ...comment]) expect(row).toEqual([expect.any(Number), expect.any(Number)]);
    await expect(panel).toContainText(board.map((row: number[]) => row[1]).join(' → ') + ' ms');
    await expect(panel).toContainText(comment.map((row: number[]) => row[1]).join(' → ') + ' ms');
  } finally { await f.close(); }
});

test('blocked browser history keeps foreground measurements in memory and skips hidden work', async ({ page }) => {
  await page.addInitScript(() => {
    const set = Storage.prototype.setItem;
    Storage.prototype.setItem = function(key, value) {
      if (key.startsWith('ac.timings.')) throw new Error('Unavailable');
      return set.call(this, key, value);
    };
  });
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const field = message(page);
    for (const deferred of [true, false]) {
      await field.evaluate((el, later) => {
        const interrupt = () => {
          Object.defineProperty(document, 'hidden', { configurable: true, value: true });
          document.dispatchEvent(new Event('visibilitychange'));
          Reflect.deleteProperty(document, 'hidden');
          document.dispatchEvent(new Event('visibilitychange'));
        };
        el.addEventListener('input', () => later ? requestAnimationFrame(interrupt) : interrupt(), { once: true });
      }, deferred);
      await field.press('a');
      await frames(page);
    }
    await field.press('c');
    await frames(page);
    await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent('pagehide')));
    const panel = await index(page);
    await expect(panel).toContainText('Storage unavailable');
    await expect(panel).toContainText('Background interval excluded');
    await expect(panel).toContainText('Comment edit · 1 sample');
  } finally { await f.close(); }
});

test('only a bounded numerical batch survives disconnect and another account starts empty', async ({ page }) => {
  const f = await started(page);
  try {
    await page.evaluate(() => {
      const now = Date.now();
      localStorage.setItem('ac.timings.commander', JSON.stringify({
        board: [[now - 6 * 86400000, 777]], comment: Array.from({ length: 22 }, () => [now, 123]),
      }));
    });
    await page.reload();
    await open(page, 'Alpha plan');
    await page.evaluate(() => {
      const later = Date.now() + 2 * 86400000;
      Date.now = () => later;
      const set = Storage.prototype.setItem;
      Storage.prototype.setItem = function(key, value) {
        if (key.startsWith('ac.timings.')) document.body.dataset.writes = String(Number(document.body.dataset.writes ?? 0) + 1);
        set.call(this, key, value);
      };
    });
    const field = message(page);
    for (const key of ['a', 'b', 'c']) { await field.press(key); await frames(page); }
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    await expect(page.locator('body')).toHaveAttribute('data-writes', '1');
    const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('ac.timings.commander')!));
    expect(saved.comment).toHaveLength(20);
    expect(saved.board).toEqual([]);
    await page.getByLabel('Access key', { exact: true }).fill(readFileSync(join(f.store, 'credentials/fixture-claude.key'), 'utf8').trim());
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    const panel = await index(page);
    await expect(panel).toContainText('Comment edit · 0 samples');
  } finally { await f.close(); }
});
