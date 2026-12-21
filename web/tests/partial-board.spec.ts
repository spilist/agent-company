import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { test, expect } from '@playwright/test';
import { Fixture, wake } from './workspace-fixture.ts';

const sizes = [{ width: 390, height: 844 }, { width: 1280, height: 800 }];

for (const viewport of sizes) {
  test(`an answered decision leaves the first screen at once at ${viewport.width}`, async ({ page }, info) => {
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
        const response = await route.fetch();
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
      stale = 2;
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
      if (phone) {
        await expect.soft.poll(() => served, { timeout: 3000 }).toBe(2);
        await expect.soft(page.getByRole('status').filter({ hasText: 'Updating' })).toBeVisible({ timeout: 3000 });
        await page.screenshot({ path: info.outputPath('stale-390.png') });
        await page.clock.fastForward(600);
      }
      await expect(cards).toHaveCount(0);
      await expect(page.getByText('Updating', { exact: false })).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });

  test(`search and Recent read the rest of a conversation held in part at ${viewport.width}`, async ({ page }, info) => {
    const f = new Fixture();
    try {
      await f.start();
      const say = async (body: string) => (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
      const talk = await say('Watch the overnight installation.'), mine = await say('Collect my notes.');
      const post = (actor: 'commander' | 'fixture-codex', thread: string, body: string) => f.apply(actor, { operation: 'comment', thread, body });
      await page.setViewportSize(viewport);
      await f.openAuthenticated(page);
      await f.whole(page);

      // Six messages arrive while the conversation stays closed: the third is never sent to the page and the fifth is cut.
      const bodies = ['One.', 'Two.', 'Three names heliotrope.', 'Four.', `${'Five is long. '.repeat(50)}zanzibar`, 'Six.'];
      for (const body of bodies) await post('fixture-codex', talk, body);
      for (const body of ['Note alpha.', 'Note bravo.', 'Note charlie.', 'Note delta.', 'Note echo.']) await post('commander', mine, body);
      const seen = async (text: string) => {
        const arrived = page.waitForResponse(async r => r.url().endsWith('/api/state') && r.status() === 200 && (await r.text()).includes(text));
        await wake(page);
        await arrived;
      };
      await seen('Note echo.');

      let release = () => {};
      let gate = new Promise<void>(done => { release = done; }), whole = 0;
      await page.route('**/api/state', async route => {
        const headers = route.request().headers();
        if (headers['ac-view'] === 'board' && !headers['ac-refresh']) { whole++; await gate; }
        await route.continue();
      });
      if (viewport.width < 900) await page.getByRole('button', { name: 'Boards and decisions', exact: true }).click();
      const search = page.getByRole('textbox', { name: 'Find a conversation', exact: true });
      const matches = page.getByRole('region', { name: 'Matching conversations', exact: true });
      await search.fill('heliotrope');
      await expect(matches).toContainText('Loading conversations…');
      await expect(matches).not.toContainText('Nothing matches.');
      await page.screenshot({ path: info.outputPath(`search-loading-${viewport.width}.png`) });
      release();
      await expect(matches.getByRole('link')).toContainText('heliotrope');
      await expect(matches).not.toContainText('Loading conversations…');
      await search.fill('zanzibar');
      await expect(matches.getByRole('link')).toContainText('zanzibar');
      await search.fill('nowhere at all');
      await expect(matches).toContainText('Nothing matches.');
      expect(whole, 'one full read served every search of an unchanged board').toBe(1);

      // An edit of a middle message is not sent either.
      const third = (await f.state()).comments.find(c => c.body === bodies[2])!;
      await search.fill('marzipan');
      await expect(matches).toContainText('Nothing matches.');
      await f.apply('fixture-codex', { operation: 'amend', thread: talk, comment: third.id, body: 'Three names marzipan.' });
      await wake(page);
      await expect(matches.getByRole('link')).toContainText('marzipan');

      // A controller's notice changes neither the coverage nor what a refresh shows, so a new search of a refreshed board reads it whole.
      const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
      try {
        db.prepare(`INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'hidden-notice',thread,'controller','The job saffron failed.',recorded_at,json_set(source,'$.kind','report_notice'),'hidden-notice' FROM workspace_comments WHERE id=?`).run(third.id);
      } finally { db.close(); }
      const refreshed = page.waitForResponse(r => r.url().endsWith('/api/state') && r.status() === 200);
      await f.read('fixture-codex', (await f.state()).comments.find(c => c.body === 'Note echo.')!);
      await wake(page);
      await refreshed;
      await search.fill('saffron');
      await expect(matches.getByRole('link')).toContainText('saffron');

      // Recent lists every message of the commander, not the ends of what arrived.
      for (const body of ['Note foxtrot.', 'Note golf.', 'Note hotel.', 'Note india.']) await post('commander', mine, body);
      await search.fill('');
      await page.getByRole('button', { name: 'Recent', exact: true }).click();
      await wake(page);
      const recent = page.locator(`[data-recent="${mine}"]`);
      for (const body of ['Note charlie.', 'Note foxtrot.', 'Note golf.', 'Note india.']) await expect(recent).toContainText(body);
    } finally { await f.closeRouted(page); }
  });
}

test('a phone opens on a marked first view without waiting for the current one', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize(sizes[0]!);
    let first = 0, release = () => {};
    const gate = new Promise<void>(done => { release = done; });
    await page.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] !== 'first') return route.continue();
      const response = await route.fetch();
      if (++first > 1) await gate;
      await route.fulfill({ response, headers: { ...response.headers(), ...(first === 1 ? { 'ac-stale': '1' } : {}) } });
    });
    await f.openAuthenticated(page);
    await expect.poll(() => first).toBe(2);
    await expect(page.getByRole('button', { name: 'Open goals and conversations', exact: true })).toBeVisible();
    await expect(page.getByRole('status').filter({ hasText: 'Updating' })).toBeVisible();
    release();
    await expect(page.getByText('Updating', { exact: false })).toHaveCount(0);
  } finally { await f.closeRouted(page); }
});
