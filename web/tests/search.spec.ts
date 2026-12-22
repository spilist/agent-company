import { test, expect, type Page } from '@playwright/test';
import { Fixture, nextPoll, pauseClock, recordState } from './workspace-fixture.ts';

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

const views = (page: Page) => page.getByRole('toolbar', { name: 'Views', exact: true });
const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
async function talks(count: number) {
  const f = new Fixture();
  await f.start();
  const threads: string[] = [];
  for (let n = 0; n < count; n++) threads.push((await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: `Matter ${n}`, session: 'fixture-codex' })).result.thread);
  await f.enroll();
  const say = (thread: string, body: string) => f.apply('fixture-codex', { operation: 'comment', thread, body });
  return { f, threads, say };
}

test('search catches up on every changed conversation after one poll', async ({ page }) => {
  test.setTimeout(60000);
  const { f, threads, say } = await talks(8);
  try {
    await pauseClock(page);
    await f.openAuthenticated(page);
    await f.whole(page);
    await page.getByLabel('Find a conversation').fill('needle');
    const matches = page.getByRole('region', { name: 'Matching conversations' }).locator('a');
    await expect(matches).toHaveCount(0);
    for (const thread of threads) for (const body of ['Note', 'A needle here', 'Later', 'Last']) await say(thread, body);
    await nextPoll(page);
    await expect(matches).toHaveCount(threads.length, { timeout: 20000 });
  } finally { await f.close(); }
});

test('an open conversation never says it is loading while search fills in another', async ({ page }) => {
  test.setTimeout(90000);
  const { f, threads: [open, other], say } = await talks(2);
  try {
    await f.openAuthenticated(page, `/agent-company/other/${open}`);
    await expect(pane(page)).toContainText('Matter 0');
    await page.getByLabel('Find a conversation').fill('needle');
    let filling = 0;
    page.on('response', async response => { if (response.url().endsWith('/api/state') && response.status() === 200) { const read = await response.json().catch(() => null); if (read?.screen_pending && read.message_state?.thread === other) filling++; } });
    await page.evaluate(() => { const observer = new MutationObserver(() => { if (document.querySelector('[data-notice="thread-filling"], .pane-body[aria-busy="true"]')) { observer.disconnect(); document.body.dataset.said = 'loading'; } }); observer.observe(document.body, { childList: true, subtree: true, attributes: true }); });
    await page.context().setOffline(true);
    for (let n = 0; n < 40; n++) await say(other!, `needle ${n} ${'word '.repeat(1500)}`);
    await page.context().setOffline(false);
    await expect(page.getByRole('region', { name: 'Matching conversations' }).locator('a')).toHaveCount(1, { timeout: 20000 });
    await expect(page.getByText('Still reading newer messages…')).toHaveCount(0, { timeout: 20000 });
    expect(filling).toBeGreaterThan(0);
    await expect(page.locator('body')).not.toHaveAttribute('data-said');
  } finally { await f.close(); }
});

for (const width of [390, 1280]) test(`decision history says an answer still on its way is loading at ${width}px`, async ({ page }) => {
  test.setTimeout(60000);
  const { f, threads: [thread], say } = await talks(1);
  let release = () => {}; const held = new Promise<void>(resolve => { release = resolve; });
  try {
    await page.setViewportSize({ width, height: 800 });
    const question = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread!)).basis, body: 'Which day?', options: ['Friday'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    await f.openAuthenticated(page);
    await f.whole(page);
    await page.route('**/api/state', async route => { if (route.request().headers()['ac-thread'] === thread) await held; await route.fallback().catch(() => {}); });
    await page.context().setOffline(true);
    await f.apply('commander', { operation: 'answer', thread, question, basis: (await f.state()).questions[0].response_basis, body: 'Friday it is.' });
    for (const n of [1, 2]) { await f.apply('commander', { operation: 'comment', thread, body: `Thanks ${n}` }); await say(thread!, `Note ${n}`); }
    await page.context().setOffline(false);
    await expect(page.locator(`[data-decision="${question}"]`)).toHaveCount(0);
    await views(page).getByRole('button', { name: 'Home', exact: true }).click();
    await page.getByRole('button', { name: 'History', exact: true }).first().click();
    const row = page.getByRole('region', { name: 'Decision history' }).locator('details', { hasText: 'Which day?' });
    await row.locator('summary').click();
    await expect(row.getByText('Loading…', { exact: false })).toHaveCount(2);
    await expect(row).not.toContainText('unavailable');
    release();
    await expect(row).toContainText('Friday it is.', { timeout: 15000 });
    await expect(row).not.toContainText('Loading…');
  } finally { release(); await f.close(); }
});

for (const width of [390, 1280]) test(`Waiting says a long message is shortened there at ${width}px`, async ({ page }) => {
  test.setTimeout(60000);
  const { f, threads: [long, short] } = await talks(2);
  try {
    await page.setViewportSize({ width, height: 800 });
    await f.openAuthenticated(page);
    await f.whole(page);
    const row = (text: string) => page.locator('[data-owed]').filter({ hasText: text });
    await f.apply('commander', { operation: 'comment', thread: long, body: `Long order ${'word '.repeat(3000)}ends here.` });
    await f.apply('commander', { operation: 'comment', thread: short, body: 'Short order.' });
    await expect(row('Short order.')).toBeVisible({ timeout: 15000 });
    await expect(row('Long order')).toContainText('Shortened here');
    await expect(row('Long order')).not.toContainText('ends here.');
    await expect(row('Short order.')).not.toContainText('Shortened here');
  } finally { await f.close(); }
});
