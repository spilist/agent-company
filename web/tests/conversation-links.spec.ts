import { test, expect, type Page } from '@playwright/test';
import { readFile, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { Fixture } from './workspace-fixture';

// A document named in a conversation opens in the reader in place: no page load, no wait for the board.
for (const width of [390, 1280]) test.describe(`conversation document links at ${width}px`, () => {
  const phone = width === 390;
  test.use({ viewport: { width, height: phone ? 844 : 800 }, hasTouch: phone, isMobile: phone });

  async function conversation(f: Fixture, page: Page) {
    await f.start();
    await f.connect(page);
    const thread = await f.say(page, 'Where is the guide?');
    await f.enroll();
    const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: (await f.thread(thread)).basis,
      title: 'Reading guide', markdown: 'Read this guide. See [development](docs/Development.md).', critique: { required: 0, reason: 'Routine fixture', exception: null } });
    const wiki = await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest });
    const said = await f.apply('fixture-codex', { operation: 'comment', thread,
      body: `See docs/Development.md, docs/Missing.md and the Reading guide. Development stays a word, as does ${thread}. ` +
        'Then docs/Roadmap.md를 읽고 (https://github.com/spilist/agent-company/blob/main/docs/Landing.md). https://example.com/docs/Other.md stays text.' });
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const message = pane.locator('.message').filter({ hasText: 'See docs/' });
    await expect(message.getByRole('link', { name: 'Reading guide', exact: true })).toBeVisible();
    return { thread, wiki: wiki.key as string, comment: said.result.comment as string, pane, message };
  }

  test('open, copy, follow and return while the board is held', async ({ page, context }) => {
    const f = new Fixture();
    const board = Promise.withResolvers<void>();
    try {
      await context.grantPermissions(['clipboard-read', 'clipboard-write']);
      const { wiki, comment, message } = await conversation(f, page);
      // Only explicit references are new links: document titles and record IDs stay words.
      // A Korean particle or closing punctuation ends the reference; another site's address stays text.
      await expect(message.getByRole('link')).toHaveText(['docs/Development.md', 'docs/Missing.md', 'Reading guide', 'docs/Roadmap.md',
        'https://github.com/spilist/agent-company/blob/main/docs/Landing.md']);
      const doc = message.getByRole('link', { name: 'docs/Development.md', exact: true });
      const origin = await page.evaluate(() => performance.timeOrigin);
      let requested = 0;
      await page.route('**/api/state', async route => { requested++; await board.promise; await route.continue(); });

      await doc.click();
      const file = page.getByRole('article', { name: 'Repository document' });
      await expect(file).toContainText('Checkout · ac / docs/Development.md');
      await expect(file.locator('.markdown')).toBeVisible();
      await expect(page.getByRole('navigation', { name: 'Wiki navigation' }).getByRole('button', { name: '← Back' })).toBeVisible();
      await file.getByRole('button', { name: 'Copy Markdown' }).click();
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await readFile(resolve('../docs/Development.md'), 'utf8'));
      await page.goBack();
      await expect(doc).toBeFocused();
      await expect(doc).toBeInViewport();

      // The wiki page, then a document it links, then Back twice and Forward twice.
      await message.getByRole('link', { name: 'Reading guide', exact: true }).click();
      const article = page.getByRole('article', { name: 'Published conclusion' });
      await expect(article).toContainText('Read this guide.');
      await article.getByRole('button', { name: 'Copy Markdown' }).click();
      const published = (await f.state()).wiki.publications.find(p => p.id === wiki)!;
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await readFile(join(f.store, published.path), 'utf8'));
      await article.getByRole('link', { name: 'development' }).click();
      await expect(file).toContainText('Checkout · ac / docs/Development.md');
      await page.goBack();
      await expect(article).toContainText('Read this guide.');
      await page.goBack();
      await expect(message.getByRole('link', { name: 'Reading guide', exact: true })).toBeFocused();
      await page.goForward();
      await expect(article).toContainText('Read this guide.');
      await page.goForward();
      await expect(file).toContainText('Checkout · ac / docs/Development.md');
      await page.goBack();
      await page.goBack();

      // A file that is not there says so in the reader.
      await message.getByRole('link', { name: 'docs/Missing.md', exact: true }).click();
      await expect(page.getByRole('alert').filter({ hasText: 'Unable to read files' })).toBeVisible();
      await page.goBack();
      await expect(message.getByRole('link', { name: 'docs/Missing.md', exact: true })).toBeFocused();

      // Everything above happened while every board request was held and without loading the page.
      // Polling may ask meanwhile; none of those requests was answered, so no body waited for one.
      expect(await page.evaluate(() => performance.timeOrigin)).toBe(origin);

      // A correction redraws the message while it is being read; Back finds the same link in it.
      await doc.click();
      await expect(file).toContainText('Checkout · ac / docs/Development.md');
      await f.apply('fixture-codex', { operation: 'amend', thread: (await f.state()).comments.find(c => c.id === comment)!.thread, comment,
        body: 'Read docs/Landing.md first, then docs/Development.md.' });
      board.resolve();
      const amended = page.getByRole('complementary', { name: 'Selected conversation', exact: true }).locator('.message').filter({ hasText: 'Read docs/Landing.md' });
      // The hidden conversation (outside the accessibility tree while reading) is redrawn with the correction before Back.
      await expect(page.locator('.message').filter({ hasText: 'Read docs/Landing.md' })).toHaveCount(1);
      expect(requested).toBeGreaterThan(0);
      await page.goBack();
      await expect(amended.getByRole('link')).toHaveText(['docs/Landing.md', 'docs/Development.md']);
      await expect(amended.getByRole('link', { name: 'docs/Development.md', exact: true })).toBeFocused();
      expect(await page.evaluate(() => performance.timeOrigin)).toBe(origin);
    } finally { board.resolve(); await f.close(); }
  });

  test('leaving before the file arrives and modified clicks leave no reader behind', async ({ page, context }) => {
    const f = new Fixture();
    const read = Promise.withResolvers<void>();
    try {
      const { message } = await conversation(f, page);
      const doc = message.getByRole('link', { name: 'docs/Development.md', exact: true });
      const started = Promise.withResolvers<void>();
      await page.route('**/api/repo-file?**', async route => { started.resolve(); await read.promise; await route.continue().catch(() => {}); });
      const cancelled = page.waitForEvent('requestfailed', request => request.url().includes('/api/repo-file?'));
      await doc.click();
      await started.promise;
      await expect(page.getByRole('article', { name: 'Repository document' })).toContainText('Loading…');
      await page.goBack();
      await expect(doc).toBeFocused();
      // Leaving aborts the read itself.
      await cancelled;
      read.resolve();
      await expect(page.getByRole('article', { name: 'Repository document' })).toHaveCount(0);
      expect(new URL(page.url()).searchParams.has('read')).toBe(false);

      const opened = context.waitForEvent('page');
      await doc.click({ modifiers: ['ControlOrMeta'] });
      await (await opened).close();
      await expect(page.getByRole('article', { name: 'Repository document' })).toHaveCount(0);
      expect(new URL(page.url()).searchParams.has('read')).toBe(false);
    } finally { read.resolve(); await f.close(); }
  });

  test('a conversation about work in another repository opens that checkout, and wiki copy recovers from a failed read', async ({ page, context }) => {
    const f = new Fixture();
    try {
      await context.grantPermissions(['clipboard-read', 'clipboard-write']);
      await f.start();
      await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Second checkout' });
      // Both checkouts hold docs/Development.md; overlord's own copy must open from overlord work.
      const other = 'Overlord development notes.';
      await writeFile(join(f.directory, 'overlord', 'docs', 'Development.md'), other);
      await f.apply('commander', { operation: 'open', title: 'Reach a running worker', body: 'Follow the board link to the terminal.', requirements: 'Show the link.', session: null, consumer: 'fixture-claude' });
      await f.enroll();
      const initial = await f.state();
      const thread = initial.comments[0].thread;
      const mission = initial.goals[0].mission;
      const task = (await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, repository: 'overlord', title: 'Open the terminal', requirements: 'Select the right pane.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object;
      const work = (await f.state()).threads.find(t => t.target.kind === 'task' && t.target.id === task)!.id;
      // Its report is also shown in the goal's own conversation, which belongs to ac.
      const expected = async () => (await f.state()).threads.find(t => t.id === work)!.basis.task!.expected;
      const take = await f.apply('fixture-codex', { operation: 'take', task, expected: await expected() });
      const reported = await f.apply('fixture-codex', { operation: 'report', task, expected: await expected(), sortie: take.result.key, summary: 'Reported against docs/Development.md.',
        evidence: [{ reference: 'docs/Development.md:1', observation: 'Read the notes.' }] });
      const reply = (await f.apply('fixture-codex', { operation: 'comment', thread: work, body: 'Reply: docs/Development.md', report: reported.result.key })).result.comment as string;
      await f.apply('fixture-codex', { operation: 'comment', thread: work, body: 'Read docs/Development.md and docs/Panes.md here.' });
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread: work, basis: (await f.thread(work)).basis,
        title: 'Terminal guide', markdown: 'Open the pane.', critique: { required: 0, reason: 'Routine fixture', exception: null } });
      const wiki = await f.apply('fixture-codex', { operation: 'publish', thread: work, proposal: proposal.key, digest: proposal.result.digest });
      await f.apply('fixture-codex', { operation: 'comment', thread: work, body: 'Then the Terminal guide.' });
      await f.connect(page);
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}/${work}`);
      const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
      const file = page.getByRole('article', { name: 'Repository document' });
      const said = pane.locator('.message').filter({ hasText: 'Read docs/Development.md and' });
      await said.getByRole('link', { name: 'docs/Development.md', exact: true }).click();
      await expect(file).toContainText('Checkout · overlord / docs/Development.md');
      await expect(file).toContainText(other);
      await page.goBack();
      await pane.getByRole('link', { name: 'docs/Panes.md', exact: true }).click();
      await expect(file).toContainText('Checkout · overlord / docs/Panes.md');
      await page.goBack();

      // A report reply corrected while it is read: Back focuses the same link in that reply, never a reused one leading elsewhere.
      await pane.locator('.reply').filter({ hasText: 'Reply: docs/Development.md' }).getByRole('link', { name: 'docs/Development.md', exact: true }).click();
      await expect(file).toContainText('Checkout · overlord / docs/Development.md');
      await f.apply('fixture-codex', { operation: 'amend', thread: work, comment: reply, body: 'Reply: docs/Panes.md, then docs/Development.md' });
      await expect(page.locator('.reply').filter({ hasText: 'docs/Panes.md, then' })).toHaveCount(1);
      await page.goBack();
      await expect(pane.locator('.reply').filter({ hasText: 'docs/Panes.md, then' }).getByRole('link', { name: 'docs/Development.md', exact: true })).toBeFocused();

      // From the goal's conversation, the overlord report's summary and evidence still open overlord's file.
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}/${thread}`);
      const card = pane.getByRole('article', { name: /^Report: / });
      // The summary and the evidence both name it.
      const named = card.locator('.prose, .evidence').getByRole('link', { name: 'docs/Development.md', exact: true });
      await expect(named).toHaveCount(2);
      for (const index of [0, 1]) {
        await named.nth(index).click();
        await expect(file).toContainText('Checkout · overlord / docs/Development.md');
        await page.goBack();
      }
      // The goal's recent wiki work opens in place too.
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}`);
      const origin = await page.evaluate(() => performance.timeOrigin);
      await page.locator('.products').getByRole('link', { name: 'Terminal guide', exact: true }).click();
      await expect(page.getByRole('article', { name: 'Published conclusion' })).toContainText('Open the pane.');
      expect(await page.evaluate(() => performance.timeOrigin)).toBe(origin);
      await page.goto(`${f.origin}/agent-company/ac/mission:${mission}/${work}`);

      // The first read of the verified source fails; Copy Markdown reads it again on demand.
      let reads = 0;
      await page.route('**/api/wiki/*', route => ++reads === 1 ? route.fulfill({ status: 503, json: { error: 'unavailable' } }) : route.continue());
      await pane.getByRole('link', { name: 'Terminal guide', exact: true }).click();
      const article = page.getByRole('article', { name: 'Published conclusion' });
      await expect(article).toContainText('Open the pane.');
      await expect.poll(() => reads).toBe(1);
      await article.getByRole('button', { name: 'Copy Markdown' }).click();
      await expect(page.getByRole('status').filter({ hasText: 'Copied' })).toBeVisible();
      const published = (await f.state()).wiki.publications.find(p => p.id === wiki.key)!;
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(await readFile(join(f.store, published.path), 'utf8'));
      await page.goBack();

      // A wiki copy still reading when the reader leaves never replaces what was copied afterwards.
      await page.unroute('**/api/wiki/*');
      const late = Promise.withResolvers<void>();
      await page.route('**/api/wiki/*', async route => { await late.promise; await route.continue().catch(() => {}); });
      await pane.getByRole('link', { name: 'Terminal guide', exact: true }).click();
      await article.getByRole('button', { name: 'Copy Markdown' }).click();
      await page.goBack();
      await said.getByRole('link', { name: 'docs/Panes.md', exact: true }).click();
      await file.getByRole('button', { name: 'Copy Markdown' }).click();
      await expect(page.getByRole('status').filter({ hasText: 'Copied' })).toBeVisible();
      const panes = await page.evaluate(() => navigator.clipboard.readText());
      late.resolve();
      await page.waitForTimeout(500);
      expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(panes);
    } finally { await f.close(); }
  });
});
