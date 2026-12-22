import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { test, expect, type Page } from '@playwright/test';
import { Fixture, nextPoll, pauseClock, recordState, wake } from './workspace-fixture.ts';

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

const sizes = [{ width: 390, height: 844 }, { width: 1280, height: 800 }];

/** The full board is read, then six messages arrive in a conversation that stays closed: the third is never sent to the page and the fifth is cut. */
const bodies = ['One.', 'Two.', 'Three names heliotrope.', 'Four.', `${'Five is long. '.repeat(50)}zanzibar`, 'Six.'];
async function heldInPart(f: Fixture, page: Page, viewport: typeof sizes[number]) {
  await f.start();
  const say = async (body: string) => (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
  const talk = await say('Watch the overnight installation.'), mine = await say('Collect my notes.');
  await page.setViewportSize(viewport);
  await f.openAuthenticated(page);
  await f.whole(page);
  for (const body of bodies) await f.apply('fixture-codex', { operation: 'comment', thread: talk, body });
  const arrived = page.waitForResponse(async r => r.url().endsWith('/api/state') && r.status() === 200 && (await r.text()).includes('Six.'));
  await wake(page);
  await arrived;
  if (viewport.width < 900) await page.getByRole('button', { name: 'Boards and decisions', exact: true }).click();
  return { talk, mine, search: page.getByRole('textbox', { name: 'Find a conversation', exact: true }), matches: page.getByRole('region', { name: 'Matching conversations', exact: true }) };
}

for (const viewport of sizes) {
  test(`an answered decision leaves the first screen at once at ${viewport.width}`, async ({ page }) => {
    const f = new Fixture(), phone = viewport.width < 900;
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Choose the installation path.', session: 'fixture-codex' })).result.thread as string;
      await f.enroll();
      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which path should stay?', options: ['Keep the first', 'Keep the second'], respondent: 'commander', affects: [], supersedes: null });
      await page.setViewportSize(viewport);
      await page.clock.install();
      await f.openAuthenticated(page);
      const cards = page.locator('[data-decision]');
      await expect(cards).toHaveCount(1);

      // The server may give the answer it held before the decision, marked, while it builds the new one.
      let held: { body: string; tag: string } | undefined, stale = 0, served = 0;
      await page.route('**/api/state', async route => {
        const headers = route.request().headers();
        if (headers['ac-view'] !== 'first') return route.continue();
        if (held && stale > 0) {
          stale--; served++;
          const marked = { etag: held.tag, 'ac-stale': '1' };
          return headers['if-none-match'] === held.tag ? route.fulfill({ status: 304, headers: marked }) : route.fulfill({ status: 200, headers: { ...marked, 'content-type': 'application/json' }, body: held!.body });
        }
        // A loaded server can mark its own answer too, and the page would then wait on the stopped clock.
        let response = await route.fetch();
        while (response.headers()['ac-stale'] === '1') response = await route.fetch();
        if (!held && response.status() === 200) held = { body: await response.text(), tag: response.headers().etag! };
        return route.fulfill({ response });
      });
      if (phone) { await page.reload(); await expect.poll(() => !!held).toBe(true); }

      const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
      await cards.first().getByRole('link', { name: 'Open decision', exact: true }).click();
      if (phone) await cards.first().getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).click();
      await pane.getByRole('button', { name: 'Keep the first', exact: true }).click();
      const send = pane.getByRole('button', { name: 'Answer', exact: true });
      if (await send.isVisible()) await send.click();
      await expect.poll(async () => (await f.state()).decisions?.length).toBe(0);
      // Until its receipt is read back, closing loads the full board to recover the submission instead of the first view.
      await expect.poll(() => page.evaluate(() => localStorage.getItem('ac.pending.actor.commander'))).toBeNull();

      // With the clock stopped no three-second poll runs, so only an immediate second read can bring the answer.
      await page.clock.pauseAt(new Date(await page.evaluate(() => Date.now()) + 1000));
      stale = 1;
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
      if (phone) await expect.poll(() => served).toBe(1);
      await expect(cards).toHaveCount(0);
      await expect(page.getByText('Updating', { exact: false })).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });

  test(`search reads the rest of a conversation held in part at ${viewport.width}`, async ({ page }, info) => {
    const f = new Fixture();
    try {
      const { search, matches } = await heldInPart(f, page, viewport);
      let release = () => {};
      const gate = new Promise<void>(done => { release = done; });
      let whole = 0;
      await page.route('**/api/state', async route => {
        const headers = route.request().headers();
        if (headers['ac-view'] === 'board' && !headers['ac-refresh']) whole++;
        await gate;
        await route.continue().catch(() => {});
      });
      await search.fill('heliotrope');
      await expect(matches).toContainText('Loading conversations…');
      await expect(matches).not.toContainText('Nothing matches.');
      await page.screenshot({ path: info.outputPath(`search-loading-${viewport.width}.png`) });
      release();
      await wake(page);
      await expect(matches.getByRole('link')).toContainText('heliotrope');
      await expect(matches).not.toContainText('Loading conversations…');
      await search.fill('zanzibar');
      await expect(matches.getByRole('link')).toContainText('zanzibar');
      await search.fill('nowhere at all');
      await expect(matches).toContainText('Nothing matches.');
      expect(whole, 'the loaded board is never read whole again').toBe(0);
    } finally { await f.closeRouted(page); }
  });

  test(`search and Recent follow an edit, a notice and messages left out of a refresh at ${viewport.width}`, async ({ page }) => {
    const f = new Fixture();
    try {
      const { talk, mine, search, matches } = await heldInPart(f, page, viewport);

      // An edit of a middle message is not sent.
      const third = (await f.state()).comments.find(c => c.body === bodies[2])!;
      await search.fill('marzipan');
      await expect(matches).toContainText('Nothing matches.');
      await f.apply('fixture-codex', { operation: 'amend', thread: talk, comment: third.id, body: 'Three names marzipan.' });
      await wake(page);
      await expect(matches.getByRole('link')).toContainText('marzipan');

      await search.fill('saffron');
      await expect(matches).toContainText('Nothing matches.');

      // A controller's notice moves no coverage and is not in a refresh, but its sequence marks the conversation, which is then read again.
      let release = () => {}, whole = 0;
      const gate = new Promise<void>(done => { release = done; });
      await page.route('**/api/state', async route => {
        const headers = route.request().headers();
        if (!headers['ac-refresh']) whole++;
        if (!headers['ac-refresh'] || headers['ac-thread'] === talk) await gate;
        await route.continue().catch(() => {});
      });
      const db = new DatabaseSync(join(f.store, 'journal.sqlite3'), { timeout: 10000 });
      try {
        db.prepare(`INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'hidden-notice',thread,'controller','The job saffron failed.',recorded_at,json_set(source,'$.kind','report_notice'),'hidden-notice' FROM workspace_comments WHERE id=?`).run(third.id);
      } finally { db.close(); }
      const refreshed = page.waitForResponse(r => r.url().endsWith('/api/state') && r.status() === 200);
      await f.read('fixture-codex', (await f.state()).comments.find(c => c.body === 'Six.')!);
      await wake(page);
      await refreshed;
      await expect(matches, 'the unchanged search notices it too').toContainText('Loading conversations…');
      await search.fill('');
      await search.fill('elsewhere');
      await expect(matches).toContainText('Loading conversations…');
      await search.fill('saffron');
      await expect(matches).toContainText('Loading conversations…');
      await expect(matches).not.toContainText('Nothing matches.');
      release();
      await expect(matches.getByRole('link')).toContainText('saffron');
      expect(whole).toBe(0);

      // Recent lists every message of the commander, not the ends of what arrived.
      const notes = ['Note alpha.', 'Note bravo.', 'Note charlie.', 'Note delta.', 'Note echo.'];
      for (const body of notes) await f.apply('commander', { operation: 'comment', thread: mine, body });
      await search.fill('');
      await page.getByRole('button', { name: 'Recent', exact: true }).click();
      await wake(page);
      const recent = page.locator(`[data-recent="${mine}"]`);
      for (const body of notes) await expect(recent).toContainText(body);
    } finally { await f.closeRouted(page); }
  });

  test(`Recent and search left open do not read the whole board for each message at ${viewport.width}`, async ({ page }) => {
    test.setTimeout(60000);
    const f = new Fixture();
    try {
      const { talk, mine, search, matches } = await heldInPart(f, page, viewport);
      let whole = 0;
      page.on('request', r => { const h = r.headers(); if (r.url().endsWith('/api/state') && h['ac-view'] === 'board' && !h['ac-refresh']) whole++; });
      const arrive = async (thread: string, actor: string, body: string) => {
        for (const part of [`${body} first.`, `${body} middle.`, `${body} third.`, `${body} fourth.`, `${body} last.`]) await f.apply(actor, { operation: 'comment', thread, body: part });
        await wake(page);
      };
      await page.getByRole('button', { name: 'Recent', exact: true }).click();
      const recent = page.getByRole('region', { name: 'Recent conversations', exact: true });
      await expect(recent).not.toContainText('Loading conversations…');
      const opened = whole;
      expect(opened).toBeLessThanOrEqual(1);
      for (const word of ['Amber', 'Birch', 'Cedar']) {
        await arrive(mine, 'commander', word);
        await expect(recent.locator(`[data-recent="${mine}"]`)).toContainText(`${word} middle.`);
      }
      expect(whole, 'Recent fills by conversation').toBe(opened);
      await search.fill('dahlia middle');
      await expect(matches).toContainText('Nothing matches.');
      const asked = whole;
      expect(asked).toBeLessThanOrEqual(opened + 1);
      for (const word of ['Dahlia', 'Elder']) {
        await arrive(talk, 'fixture-codex', word);
        await search.fill(`${word} middle`);
        await expect(matches.getByRole('link')).toContainText(`${word} middle.`);
      }
      expect(whole, 'an open search fills by conversation').toBe(asked);
    } finally { await f.closeRouted(page); }
  });
}

test('a phone opens on a marked first view and keeps the mark until a current one arrives', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize(sizes[0]!);
    let first = 0, release = () => {};
    const gate = new Promise<void>(done => { release = done; });
    await page.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] !== 'first') return route.continue();
      const response = await route.fetch();
      const turn = ++first;
      if (turn > 2) await gate;
      await route.fulfill({ response, headers: { ...response.headers(), 'ac-stale': turn > 2 ? '0' : '1' } });
    });
    await f.openAuthenticated(page);
    await expect.poll(() => first).toBe(3);
    await expect(page.getByRole('button', { name: 'Open goals and conversations', exact: true })).toBeVisible();
    await expect(page.getByRole('status').filter({ hasText: 'Updating' })).toBeVisible();
    await page.screenshot({ path: info.outputPath('stale-390.png') });
    release();
    await expect(page.getByText('Updating', { exact: false })).toHaveCount(0);
  } finally { await f.closeRouted(page); }
});

for (const leave of ['a matching board opens', 'Back leaves a conversation'] as const) {
  test(`a phone search kept while ${leave} still finishes`, async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Everything else can wait.', session: 'fixture-codex' })).result.thread as string;
      await page.setViewportSize(sizes[0]!);
      await f.openAuthenticated(page, '/agent-company/other');
      await expect(page.getByRole('heading', { level: 1, name: 'Everything else', exact: true })).toBeVisible();
      const back = leave.startsWith('Back');
      if (back) {
        await page.locator(`article[data-thread="${thread}"] .note-content`).click();
        await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
        await expect(page).toHaveURL(new RegExp(`${thread}$`));
      }
      let release = () => {}, asked = 0;
      const gate = new Promise<void>(done => { release = done; });
      await page.route('**/api/state', async route => {
        if (route.request().headers()['ac-scope']) return route.continue();
        asked++;
        await gate;
        await route.continue().catch(() => {});
      });
      const menu = page.getByRole('button', { name: 'Boards and decisions', exact: true });
      await menu.click();
      await page.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('everything else');
      await expect.poll(() => asked).toBeGreaterThan(0);
      if (back) await page.goBack();
      else { await page.getByRole('region', { name: 'Matching boards', exact: true }).getByRole('link').click(); await menu.click(); }
      release();
      await expect(page.getByRole('region', { name: 'Matching conversations', exact: true }).getByRole('link')).toContainText('Everything else can wait.');
    } finally { await f.closeRouted(page); }
  });
}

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
    await expect(page.getByText('Loading conversations…')).toHaveCount(0, { timeout: 20000 });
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
