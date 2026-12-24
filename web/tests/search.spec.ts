import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { test, expect, type Locator, type Page } from '@playwright/test';
import { stood } from './comment-fixture.ts';
import { Fixture, nextPoll, pauseClock, wake } from './workspace-fixture.ts';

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

const sizes = [{ width: 390, height: 844 }, { width: 1280, height: 800 }];

/** The full board is read, then six messages arrive in a conversation that stays closed: the third is never sent to the page and the fifth is cut. */
const bodies = ['One.', 'Two.', 'Three names heliotrope.', 'Four.', `${'Five is long. '.repeat(50)}zanzibar`, `${'Six is newest. '.repeat(50)}vermilion`];
async function heldInPart(f: Fixture, page: Page, viewport: typeof sizes[number]) {
  await f.start();
  const say = async (body: string) => (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
  const talk = await say('Watch the overnight installation.'), mine = await say('Collect my notes.');
  await page.setViewportSize(viewport);
  await f.openAuthenticated(page);
  await f.whole(page);
  for (const body of bodies) await f.apply('fixture-codex', { operation: 'comment', thread: talk, body });
  const arrived = page.waitForResponse(async r => r.url().endsWith('/api/state') && r.status() === 200 && (await r.text()).includes('Six is newest.'));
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
      await (await stood(pane.getByRole('button', { name: 'Keep the first', exact: true }))).click();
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
      const { talk, search, matches } = await heldInPart(f, page, viewport);
      if (viewport.width >= 900) {
        await f.zoom(page);
        await expect(page.locator(`article[data-thread="${talk}"]`)).toContainText('7 ↗');
      }
      let release = () => {};
      const gate = new Promise<void>(done => { release = done; });
      let whole = 0;
      page.on('request', r => { const h = r.headers(); if (h['ac-view'] === 'board' && !h['ac-refresh']) whole++; });
      await page.route('**/api/find?*', async route => { await gate; await route.continue().catch(() => {}); });
      await search.fill('overnight');
      await expect(matches.getByRole('link')).toContainText('overnight');
      await search.fill('heliotrope');
      await expect(matches).toContainText('Searching every message…');
      await expect(matches).not.toContainText('Nothing matches.');
      await page.screenshot({ path: info.outputPath(`search-loading-${viewport.width}.png`) });
      release();
      await expect(matches.getByRole('link')).toContainText('heliotrope');
      await expect(matches).not.toContainText('Searching every message…');
      for (const ending of ['zanzibar', 'vermilion']) {
        await search.fill(ending);
        await expect(matches.getByRole('link')).toContainText(ending);
      }
      await search.fill('nowhere at all');
      await expect(matches).toContainText('Nothing matches.');
      expect(whole, 'the loaded board is never read whole again').toBe(0);
      await expect(page.getByRole('button', { name: /Reconnect/ })).toHaveCount(0);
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
      page.on('request', r => { const h = r.headers(); if (h['ac-view'] === 'board' && !h['ac-refresh']) whole++; });
      await page.route('**/api/find?*', async route => { await gate; await route.continue().catch(() => {}); });
      const db = new DatabaseSync(join(f.store, 'journal.sqlite3'), { timeout: 10000 });
      try {
        db.prepare(`INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'hidden-notice',thread,'controller','The job saffron failed.',recorded_at,json_set(source,'$.kind','report_notice'),'hidden-notice' FROM workspace_comments WHERE id=?`).run(third.id);
      } finally { db.close(); }
      const refreshed = page.waitForResponse(r => r.url().endsWith('/api/state') && r.status() === 200);
      await f.read('fixture-codex', (await f.state()).comments.find(c => c.body === bodies[5])!);
      await wake(page);
      await refreshed;
      await expect(matches, 'the unchanged search notices it too').toContainText('Searching every message…');
      for (const next of ['', 'elsewhere', 'saffron']) {
        await search.fill(next);
        if (next) await expect(matches).toContainText('Searching every message…');
      }
      await expect(matches).not.toContainText('Nothing matches.');
      release();
      await expect(matches.getByRole('link')).toContainText('saffron');
      expect(whole).toBe(0);

      // Recent lists each message of the commander, not the last one of a conversation.
      const notes = ['Note alpha.', 'Note bravo.', 'Note charlie.', 'Note delta.', 'Note echo.'];
      for (const body of notes) await f.apply('commander', { operation: 'comment', thread: mine, body });
      await search.fill('');
      await page.getByRole('button', { name: 'Recent', exact: true }).click();
      await wake(page);
      await expect(page.locator(`[data-recent="${mine}"] .said`).first()).toHaveText('Note echo.');
      expect((await page.locator(`[data-recent="${mine}"] .said`).allTextContents()).slice(0, 5)).toEqual(notes.toReversed());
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
      await expect(recent).toContainText('Collect my notes.'); await expect(recent).not.toContainText('Loading conversations…');
      const opened = whole; expect(opened).toBeLessThanOrEqual(1);
      for (const word of ['Amber', 'Birch', 'Cedar']) {
        await arrive(mine, 'commander', word);
        await expect(recent.locator(`[data-recent="${mine}"]`).filter({ hasText: `${word} middle.` })).toHaveCount(1);
      }
      expect(whole, 'Recent reads no whole board').toBe(opened);
      await search.fill('dahlia middle');
      await expect(matches).toContainText('Nothing matches.');
      const asked = whole;
      expect(asked).toBeLessThanOrEqual(opened + 1);
      for (const word of ['Dahlia', 'Elder']) {
        await arrive(talk, 'fixture-codex', word);
        await search.fill(`${word} middle`);
        await expect(matches.getByRole('link')).toContainText(`${word} middle.`);
      }
      expect(whole, 'an open search reads no whole board').toBe(asked);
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

test('search says what it searched once a search fails, and searches again', async ({ page }) => {
  const f = new Fixture();
  try {
    const { search, matches } = await heldInPart(f, page, sizes[1]!);
    await page.route('**/api/find?*', route => route.abort('connectionrefused'));
    await search.fill('heliotrope');
    await expect(matches).toContainText('Only the messages loaded here were searched.');
    await expect(matches).not.toContainText('Nothing matches.');
    await page.unroute('**/api/find?*');
    await expect(matches.getByRole('link')).toContainText('heliotrope');
    await expect(matches).not.toContainText('were searched');
  } finally { await f.closeRouted(page); }
});

for (const [viewport, tap] of [[sizes[0]!, 'later'], [sizes[0]!, 'at once'], [sizes[1]!, 'later']] as const) test(`Recent lists every message of yours before the rest, while it cannot be loaded, and when the connection returns, at ${viewport.width}, tapped ${tap}`, async ({ page }) => {
  test.setTimeout(60000);
  const { f, threads: [long] } = await talks(1);
  let release = () => {}; const gate = new Promise<void>(done => { release = done; });
  try {
    for (let n = 0; n < 40; n++) await f.apply('commander', { operation: 'comment', thread: long!, body: `Order ${n} ${'word '.repeat(7000)}` });
    let failing = false; await page.route('**/api/state', route => failing || route.request().headers()['ac-after'] ? gate.then(() => route.abort('connectionrefused')) : route.continue());
    await page.setViewportSize(viewport); await f.openAuthenticated(page, `/agent-company/other/${long}`); if (tap === 'later') await expect(page.locator('.pane-body')).toContainText('Order 39');
    await page.evaluate(() => { let seen = false; new MutationObserver(() => { const now = !!document.querySelector('[aria-label="Recent conversations"]')?.textContent?.includes('Order 20 word'); if (seen && !now) document.body.dataset.lost = ''; seen ||= now; }).observe(document.body, { subtree: true, childList: true, characterData: true }); });
    await page.getByRole('button', { name: 'Recent', exact: true }).click(); const recent = page.getByRole('region', { name: 'Recent conversations', exact: true });
    await expect(recent).toContainText('Order 0 word');
    await expect(recent).not.toContainText('No messages from you yet.');
    failing = true;
    release();
    await page.waitForEvent('requestfailed');
    const all = [...Array.from({ length: 40 }, (_, n) => `Order ${39 - n} word`), 'Matter 0'], shown = () => recent.locator('.said').allTextContents().then(rows => rows.map(row => row.split(' ').slice(0, 3).join(' ')));
    expect(await shown()).toEqual(all);
    await page.unrouteAll({ behavior: 'wait' });
    await f.apply('commander', { operation: 'comment', thread: long!, body: 'Order 40 word' });
    await expect.poll(shown, { timeout: 20000 }).toEqual(['Order 40 word', ...all]); await expect(page.locator('body')).not.toHaveAttribute('data-lost');
  } finally { release(); await f.closeRouted(page); }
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

test('an open conversation never says it is loading while search looks in another', async ({ page }) => {
  test.setTimeout(90000);
  const { f, threads: [open, other], say } = await talks(2);
  try {
    await f.openAuthenticated(page, `/agent-company/other/${open}`);
    await expect(pane(page)).toContainText('Matter 0');
    await page.getByLabel('Find a conversation').fill('needle');
    await page.evaluate(() => { const observer = new MutationObserver(() => { if (document.querySelector('[data-notice="conversation-rest"], .pane-body[aria-busy="true"]')) { observer.disconnect(); document.body.dataset.said = 'loading'; } }); observer.observe(document.body, { childList: true, subtree: true, attributes: true }); });
    await page.context().setOffline(true);
    for (let n = 0; n < 40; n++) await say(other!, `needle ${n} ${'word '.repeat(1500)}`);
    await page.context().setOffline(false);
    await expect(page.getByRole('region', { name: 'Matching conversations' }).locator('a')).toHaveCount(1, { timeout: 20000 });
    await expect(page.getByText('Searching every message…')).toHaveCount(0, { timeout: 20000 });
    await page.waitForResponse(response => response.request().headers()['ac-thread'] === open);
    await expect(page.locator('body')).not.toHaveAttribute('data-said');
  } finally { await f.close(); }
});

for (const width of [390, 1280]) test(`decision history says that the rest of a conversation is loading at ${width}px`, async ({ page }) => {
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
    await expect(row.getByText('Loading the rest of this conversation…')).toHaveCount(1);
    await expect(row).not.toContainText('unavailable');
    release();
    await expect(row).toContainText('Friday it is.', { timeout: 15000 });
    await expect(row).not.toContainText('Loading the rest');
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

const handset = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const loading = 'Loading the rest of this conversation…', failed = 'Not all of this conversation is here.';

/** Alpha with two pieces of work and Beta with one; each other conversation has more messages than a folded one keeps. */
async function company() {
  const f = new Fixture();
  await f.start();
  const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Make first use work.', session: 'fixture-codex' })).result.thread as string;
  await f.enroll();
  const codex = (command: Record<string, unknown> & { operation: string }) => f.apply('fixture-codex', command);
  const source = (await f.state()).comments[0].source;
  const goal = async (name: string) => {
    const mission = (await codex({ operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: `${name} works`, intent: 'Own failures.', source, reason: 'Interpret the request' })).result.object as string;
    await f.apply('commander', { operation: 'place_goal', mission, area: 'board', previous: null, reason: 'Short label.', mission_revision: 1, display_title: `${name} works` });
    return mission;
  };
  const work = async (mission: string, title: string) => (await codex({ operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title, requirements: 'Do it.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
  const alpha = await goal('Alpha'), beta = await goal('Beta');
  const task = await work(alpha, 'Observe Alpha'), near = await work(alpha, 'Second Alpha'), far = await work(beta, 'Observe Beta');
  const asked: Record<string, string> = {};
  for (const other of [near, far]) {
    const question = asked[other] = (await codex({ operation: 'question', thread: other, basis: (await f.thread(other)).basis, body: 'Which door?', grounds: `${'The red door sticks. '.repeat(50)}Except on Sunday.`, options: ['Red'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    await codex({ operation: 'comment', thread: other, body: 'After the question.' });
    await f.apply('commander', { operation: 'answer', thread: other, question, basis: (await f.state()).questions.find(q => q.id === question)!.response_basis, body: `${'Not the red one. '.repeat(60)}Ever.` });
    await f.apply('commander', { operation: 'comment', thread: other, body: 'Later order.' });
    for (let n = 0; n < 4; n++) await codex({ operation: 'comment', thread: other, body: `Step ${n}` });
  }
  return { f, codex, task, near, far, asked, at: `/agent-company/ac/mission:${alpha}` };
}
/** Holds the reads that `late` names, until they are made to fail and later let through. */
async function hold(page: Page, late: (headers: Record<string, string>) => boolean) {
  let release = () => {}, through = false; const held = new Promise<void>(resolve => { release = resolve; });
  await page.route('**/api/state', async route => {
    if (!through && late(route.request().headers())) { await held; if (!through) return route.abort().catch(() => {}); }
    await route.fallback().catch(() => {});
  });
  return { fail: () => release(), arrive() { through = true; release(); } };
}
/** While the read is held and after it failed the view says so and claims nothing; afterwards the text is whole. */
async function says(view: Locator, read: Awaited<ReturnType<typeof hold>>, never: string[], whole: string[]) {
  for (const words of [loading, failed]) {
    await expect(view.getByText(words).first()).toBeVisible({ timeout: 20000 });
    for (const text of never) await expect(view.getByText(text, { exact: true })).toHaveCount(0);
    read.fail();
  }
  read.arrive();
  for (const text of whole) await expect(view).toContainText(text, { timeout: 20000 });
  for (const words of [loading, failed]) await expect(view.getByText(words)).toHaveCount(0);
}

for (const where of ['near', 'far'] as const) for (const kind of ['thread', 'decision'] as const) test(`the reader says when a ${kind} on ${where === 'near' ? 'the open' : 'another'} goal is not all here`, async ({ browser }) => {
  test.setTimeout(120000);
  const { f, codex, task, asked, at, ...made } = await company(), context = await browser.newContext(handset);
  try {
    const other = made[where], page = await context.newPage();
    await codex({ operation: 'comment', thread: task, body: `See ${f.origin}/agent-company/?read=thread&id=${other} please.` });
    await f.openAuthenticated(page, `${at}/${task}`);
    const link = pane(page).locator('[data-entry] a[data-reader]').last();
    await expect(link).toBeVisible();
    const read = await hold(page, headers => !headers['ac-scope']);
    // A scoped answer leaves out another goal's settled decision, so the page links to none; its address opens the same reader.
    if (kind === 'decision') await link.evaluate((a, href) => a.setAttribute('href', href), `/agent-company/?read=decision&id=${asked[other]}`);
    await link.tap();
    await says(page.locator('main.reader-stage'), read, ['No messages.', 'Record not found.'], kind === 'thread' ? ['Which door?', 'Ever.', 'Step 0', 'Step 3'] : ['Decision · answered', 'Except on Sunday.', 'Ever.']);
  } finally { await context.close(); await f.close(); }
});

test('Knowledge says when a proposal is not all here, and never draws it empty', async ({ browser }) => {
  test.setTimeout(120000);
  const { f, codex, near, at } = await company(), context = await browser.newContext(handset);
  try {
    const page = await context.newPage(), adopted = pane(page).getByText('Knowledge grows from the conversation.');
    await codex({ operation: 'propose', thread: near, basis: (await f.thread(near)).basis, title: 'Handbook', markdown: 'The door sticks on Sunday.', critique: { required: 0, reason: 'Routine fixture', exception: null } });
    await f.openAuthenticated(page, at);
    await expect(page.getByRole('heading', { level: 1, name: 'Alpha works', exact: true })).toBeVisible();
    const read = await hold(page, headers => headers['ac-thread'] === near);
    await page.getByRole('button', { name: /Second Alpha/ }).first().tap();
    await pane(page).getByRole('button', { name: 'Knowledge', exact: true }).tap();
    const proposal = pane(page).locator('details.proposal').first();
    await proposal.locator('summary').first().tap();
    await expect(adopted).toHaveCount(0);
    await says(proposal, read, ['Exact Markdown & provenance'], ['The door sticks on Sunday.', 'Exact Markdown & provenance']);
    await expect(adopted).toBeVisible();
  } finally { await context.close(); await f.close(); }
});

test('Knowledge never shows the reviews read before as all of them', async ({ browser }) => {
  test.setTimeout(120000);
  const { f, codex, task, near, at } = await company(), context = await browser.newContext(handset);
  try {
    const { key } = await codex({ operation: 'propose', thread: near, basis: (await f.thread(near)).basis, title: 'Handbook', markdown: 'The door sticks on Sunday.', critique: { required: 0, reason: 'Routine fixture', exception: null } });
    const { digest, basis } = (await f.state()).wiki.proposals.find(p => p.id === key)!, evidence = [{ reference: 'fixture', observation: 'Read it.' }];
    const review = (verdict: 'pass' | 'block') => codex({ operation: 'review', thread: near, proposal: key, review: { digest, basis, context: verdict, lens: 'Doors', evidence, verdict, complete: true, available: true, unread: 'None.', findings: verdict === 'block' ? [{ id: 'F1', description: 'There is no door.', evidence }] : [] } });
    await review('pass');
    const page = await context.newPage(), note = (name: RegExp) => page.locator('.note-content').filter({ hasText: name }).first(), close = page.getByRole('button', { name: 'Close conversation', exact: true });
    await f.openAuthenticated(page, at);
    await note(/Second Alpha/).tap();
    await pane(page).getByRole('button', { name: 'Knowledge', exact: true }).tap();
    const proposal = pane(page).locator('details.proposal').first();
    await proposal.locator('summary').first().tap();
    await expect(proposal).toContainText('delivered pass');
    await close.tap(); await note(/Observe Alpha/).tap();
    await expect(pane(page).getByRole('heading', { name: 'Observe Alpha' })).toBeVisible();
    await review('block'); await codex({ operation: 'comment', thread: task, body: 'The block is recorded.' });
    await expect(pane(page)).toContainText('The block is recorded.', { timeout: 15000 });
    const read = await hold(page, headers => headers['ac-thread'] === near);
    await close.tap(); await note(/Second Alpha/).tap(); await proposal.locator('summary').first().tap();
    await says(proposal, read, ['Exact Markdown & provenance'], ['delivered pass', 'delivered block']);
  } finally { await context.close(); await f.close(); }
});

test('an open conversation says when its rest could not be loaded, whatever is being sent, and covers no message', async ({ browser }) => {
  test.setTimeout(120000);
  const { f, near, at } = await company(), context = await browser.newContext({ ...handset, viewport: { width: 390, height: 500 } });
  try {
    const page = await context.newPage(), body = page.locator('.pane-body'), notice = pane(page).locator('.jump');
    await f.openAuthenticated(page, at);
    const read = await hold(page, headers => headers['ac-thread'] === near);
    await page.route('**/api/commands', () => {});
    await page.getByRole('button', { name: /Second Alpha/ }).first().tap();
    await pane(page).getByRole('textbox', { name: 'Message', exact: true }).fill('My words');
    await pane(page).getByRole('button', { name: 'Send', exact: true }).tap();
    await expect(body).toContainText('My words');
    await body.evaluate(el => el.scrollTo(0, 0));
    for (const words of [loading, failed]) {
      await expect(notice.getByText(words)).toBeInViewport({ ratio: 1, timeout: 20000 });
      await expect(notice).not.toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
      read.fail();
    }
    await body.evaluate(el => el.scrollTo(0, el.scrollHeight));
    const last = (await body.getByText('My words').boundingBox())!, over = (await notice.boundingBox())!;
    expect(last.y + last.height).toBeLessThanOrEqual(over.y);
    read.arrive();
    await expect(body).toContainText('Step 0', { timeout: 20000 });
    for (const words of [loading, failed]) await expect(pane(page).getByText(words)).toHaveCount(0);
  } finally { await context.close(); await f.close(); }
});

test('the notice of a missing rest, the last message and the one input stay apart over the phone keyboard', async ({ browser }, info) => {
  test.setTimeout(120000);
  const { f, codex, near, at } = await company(), context = await browser.newContext(handset);
  try {
    await codex({ operation: 'question', thread: near, basis: (await f.thread(near)).basis, body: 'Which window?', options: ['Left'], respondent: 'commander', affects: [], supersedes: null });
    const page = await context.newPage(), body = page.locator('.pane-body'), notice = pane(page).locator('.jump');
    await f.openAuthenticated(page, at);
    const read = await hold(page, headers => headers['ac-thread'] === near);
    await page.getByRole('button', { name: /Second Alpha/ }).first().tap();
    await pane(page).getByRole('button', { name: 'Answer the decision', exact: true }).tap();
    const input = pane(page).locator(':scope > form.composer textarea');
    await expect(input).toHaveCount(1);
    await input.tap();
    await input.fill('My reason');
    const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
    await expect(keyboard).toBeVisible();
    for (const words of [loading, failed]) {
      await expect(notice.getByText(words)).toBeInViewport({ ratio: 1, timeout: 20000 });
      await body.evaluate(el => el.scrollTo(0, el.scrollHeight));
      const last = await body.locator('article').last().boundingBox(), over = (await notice.boundingBox())!, form = (await pane(page).locator(':scope > form.composer').boundingBox())!, field = (await input.boundingBox())!, keys = (await keyboard.boundingBox())!;
      expect(last!.y + last!.height, 'the last message ends above the notice').toBeLessThanOrEqual(over.y);
      expect(over.y + over.height, 'the notice ends above the input').toBeLessThanOrEqual(form.y);
      expect(field.y + field.height, 'the input ends above the keyboard').toBeLessThanOrEqual(keys.y);
      await expect(input).toHaveValue('My reason');
      await page.screenshot({ path: info.outputPath(`rest-keyboard-${words === loading ? 'loading' : 'failed'}.png`) });
      read.fail();
    }
    read.arrive();
    await expect(notice).toHaveCount(0, { timeout: 20000 });
    await expect(input).toHaveValue('My reason');
    await expect(pane(page).locator('.target')).toContainText('Answering Which window?');
  } finally { await context.close(); await f.close(); }
});

test('History says when a decision settled meanwhile is not all here', async ({ browser }) => {
  test.setTimeout(120000);
  const { f, codex, task } = await company(), context = await browser.newContext(handset);
  try {
    const page = await context.newPage();
    await f.openAuthenticated(page); await f.whole(page);
    await page.getByRole('button', { name: 'History', exact: true }).first().tap();
    const read = await hold(page, headers => headers['ac-thread'] === task);
    await context.setOffline(true);
    // Past 8 KB the server shortens the question row for good; its message has all of it.
    const question = (await codex({ operation: 'question', thread: task, basis: (await f.thread(task)).basis, body: `Which window? ${'word '.repeat(2000)}Last word.`, grounds: `${'It rattles. '.repeat(80)}Except in May.`, options: ['Left'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    await f.apply('commander', { operation: 'answer', thread: task, question, basis: (await f.state()).questions.find(q => q.id === question)!.response_basis, body: `${'The left one. '.repeat(60)}Not the right one.` });
    await context.setOffline(false);
    const row = page.getByRole('region', { name: 'Decision history' }).locator('details', { hasText: 'Which window?' });
    await row.locator('summary').tap({ timeout: 20000 });
    await says(row, read, ['Answer unavailable', 'Time unavailable'], ['Not the right one.', 'Except in May.', 'Last word.']);
  } finally { await context.close(); await f.close(); }
});

test('a shortened condition says so within a phone screen', async ({ browser }) => {
  test.setTimeout(60000);
  const { f, at } = await company(), context = await browser.newContext(handset);
  try {
    const page = await context.newPage();
    await page.route('**/api/state', async route => {
      const response = await route.fetch({ headers: { ...route.request().headers(), 'ac-base': '' } }); if (response.status() !== 200) return route.fulfill({ response });
      const board = await response.json();
      for (const goal of board.goals ?? []) for (const work of goal.work ?? []) for (const condition of work.conditions ?? []) Object.assign(condition, { text: `${'long condition words '.repeat(8)}…`, text_preview: true });
      await route.fulfill({ response, json: board });
    });
    await f.openAuthenticated(page, at);
    await expect(page.locator('.conds').getByText('Shortened here').first()).toBeInViewport({ ratio: 1 });
    await page.unrouteAll({ behavior: 'ignoreErrors' });
  } finally { await context.close(); await f.close(); }
});
