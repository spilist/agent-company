import { test, expect } from '@playwright/test';
import { Fixture, recordState } from './workspace-fixture.ts';

test('search finds an earlier message and still finds boards', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'An earlier unique observation remains searchable.');
    await f.reply(page, 'A later response replaces the recent preview.');
    const original = (await f.state()).comments.find(c => c.thread === thread && c.body.includes('unique observation'))!;
    await f.apply('commander', { operation: 'amend', thread, comment: original.id, body: 'Corrected wording.' });
    await page.reload();
    const search = page.getByRole('textbox', { name: 'Find a conversation' });
    await search.fill('unique observation');
    await expect(page.getByRole('region', { name: 'Matching conversations' })).toContainText('unique observation');
    await expect(page.getByRole('region', { name: 'Matching boards' })).toHaveCount(0);
    await search.fill('Everything else');
    await expect(page.getByRole('region', { name: 'Matching boards' }).getByText('Everything else')).toBeVisible();
  } finally { await f.close(); }
});

test('search keeps what is loaded and fills in a changed conversation while a full board read cannot finish', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Plan the garden.');
    await f.enroll();
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    let release = () => {}; const held = new Promise<void>(resolve => { release = resolve; });
    await page.route('**/api/state', async route => { await held; await route.continue().catch(() => {}); });
    for (let n = 1; n <= 7; n++) await f.apply('fixture-codex', { operation: 'comment', thread, body: n === 4 ? 'The hidden middle word.' : n === 7 ? `${'long '.repeat(150)}the distant ending.` : `Note ${n}` });
    release();
    await expect(page.locator(`article[data-thread="${thread}"]`)).toContainText('8 ↗');
    const reads = recordState(page);
    await page.route('**/api/state', route => route.request().headers()['ac-refresh'] ? route.continue() : new Promise(() => {}));
    const search = page.getByRole('textbox', { name: 'Find a conversation' });
    const matches = page.getByRole('region', { name: 'Matching conversations' });
    for (const words of ['Plan the garden', 'hidden middle word', 'distant ending']) {
      await search.fill(words);
      await expect(matches).toContainText(words, { timeout: 15000 });
    }
    expect(reads.filter(read => read.whole)).toEqual([]);
    await expect(page.getByRole('button', { name: /Reconnect/ })).toHaveCount(0);
  } finally { await f.close(); }
});
