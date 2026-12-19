import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

for (const width of [390, 1280]) {
  test(`one decision survives replacement and old links explain closure at ${width}px`, async ({ browser }, info) => {
    const f = new Fixture();
    const context = await browser.newContext({ viewport: { width, height: width === 390 ? 844 : 800 }, hasTouch: width === 390, isMobile: width === 390 });
    const page = await context.newPage();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Plan today', session: 'fixture-codex' })).result.thread;
      await f.enroll();
      await f.connect(page);
      const ask = async (body: string, grounds?: string) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body, grounds, options: ['Keep it'], respondent: 'commander', affects: [], supersedes: null })).key;
      const cards = page.locator('[data-decision]');
      const original = await ask('Which goals should we keep?', 'Retain the original calendar.');
      await expect(cards).toHaveCount(1);
      const href = await cards.locator('a.grounds').getAttribute('href');
      await f.apply('commander', { operation: 'request_mend', thread, question: original, reason: 'Focus on the schedule.' });
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Redo this decision: unrelated text' });
      const next = await ask('Keep the daily schedule?');
      await expect(cards).toContainText('replaces an earlier decision');
      await expect(cards).toHaveCount(1);
      await page.screenshot({ path: info.outputPath(`replacement-${width}.png`) });
      await cards.getByRole('link', { name: 'Open decision' }).click();
      await expect(page.locator('.redone')).toContainText('Focus on the schedule.');
      await page.locator('[data-decision-target]').getByRole('button', { name: 'Keep it', exact: true }).click();
      await expect(cards).toHaveCount(0);
      await page.goto(new URL(href!, page.url()).href);
      const old = page.locator(`[data-decision-target="${original}"]`);
      await expect(old).toContainText('fixture-codex replaced this decision');
      await expect(page.locator(`[data-decision-target="${next}"] [data-state="answered"]`)).toBeVisible();
      await expect(old.getByText('Retain the original calendar.', { exact: true })).toBeVisible();
      await page.screenshot({ path: info.outputPath(`answered-${width}.png`) });
      const recognized = await ask('Keep this milestone?');
      await page.goto(new URL(href!.replace(original, recognized), page.url()).href);
      const decision = page.locator(`[data-decision-target="${recognized}"]`);
      const words = 'Leave that milestone in place.';
      await decision.getByLabel('Your answer', { exact: true }).fill(words);
      await decision.getByRole('button', { name: 'Comment', exact: true }).click();
      await expect(decision.getByLabel('Your answer', { exact: true })).toHaveValue('');
      const read = f.show();
      expect(read.questions.find(q => q.id === recognized)!.answer).toBeNull();
      const comment = read.comments.find(c => c.body === words)!.id;
      const digest = f.show().comments.find(c => c.id === comment)!.source.snapshot;
      await f.apply('fixture-codex', { operation: 'recognize_answer', thread, question: recognized, basis: f.thread(thread).basis, comment, digest, choice: 'Keep it', rationale: 'The commander asked to retain this milestone.' });
      await page.goto(new URL(href!.replace(original, recognized), page.url()).href);
      await expect(page.locator(`[data-decision-target="${recognized}"]`)).toContainText("fixture-codex recorded the commander's comment as Keep it.");
      await expect(page.locator(`[data-decision-target="${recognized}"]`)).toContainText('The commander asked to retain this milestone.');
      const question = await ask('Which tools should run?', 'Review both launch schedules.');
      const reason = 'Both tools can start automatically, as you clarified in the conversation.';
      await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question, reason });
      await page.goto(new URL(href!.replace(original, question), page.url()).href);
      const closed = page.locator(`[data-decision-target="${question}"]`);
      await expect(closed).toContainText('Withdrawn by fixture-codex');
      await expect(closed).toContainText(reason);
      await expect(closed).toBeInViewport();
      await expect(closed.getByText('Review both launch schedules.', { exact: true })).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      await page.screenshot({ path: info.outputPath(`withdrawn-${width}.png`) });
      await page.goto(`${f.origin}/agent-company/`);
      await f.whole(page);
      await expect(page.getByText('No decision is waiting for you.')).toBeVisible();
      await expect(page.locator(`[data-thread="${thread}"]`).first()).toContainText(`Withdrawn · ${reason}`);
    } finally {
      await context.close();
      await f.close();
    }
  });

  test(`read closed decisions by respondent on demand at ${width}px`, async ({ browser }, info) => {
    const f = new Fixture();
    const context = await browser.newContext({ viewport: { width, height: width === 390 ? 844 : 800 }, hasTouch: width === 390, isMobile: width === 390 });
    const page = await context.newPage();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Planning', session: 'fixture-codex' })).result.thread;
      await f.enroll();
      const ask = (body: string, respondent = 'commander', supersedes: string | null = null) => f.apply('fixture-codex', {
        operation: 'question', thread, basis: f.thread(thread).basis, body, respondent, options: ['Keep'], grounds: 'A record for next year.', affects: [], supersedes,
      });
      const own = await ask('Archive the report?', 'fixture-codex');
      await f.apply('fixture-codex', { operation: 'answer', thread, question: own.key, basis: own.result.response_basis, body: 'Keep the original' });
      const human = await ask('Keep the date?', 'commander', own.key);
      const words = 'Leave the date alone.';
      await f.apply('commander', { operation: 'comment', thread, body: words });
      const comment = f.show().comments.find(c => c.body === words)!;
      const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Records', session: 'fixture-codex' })).result.thread;
      const unknown = await f.apply('fixture-codex', { operation: 'question', thread: other, basis: f.thread(other).basis, body: 'Legacy decision?', respondent: 'fixture-codex', options: ['Keep'], affects: [], supersedes: null });
      await f.apply('fixture-codex', { operation: 'answer', thread: other, question: unknown.key, basis: unknown.result.response_basis, body: 'No role recorded' });
      const recognized = await f.apply('fixture-codex', { operation: 'recognize_answer', thread, question: human.key, basis: f.thread(thread).basis, comment: comment.id, digest: comment.source.snapshot, choice: 'Keep', rationale: 'The date was confirmed.' });
      await ask('Original schedule?', 'commander', human.key);
      const replacement = await ask('New schedule?');
      await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question: replacement.key, reason: 'Scheduled already.' });
      if (width !== 390) await ask('Still pending?');

      // Count only reads caused by connecting and opening History.
      await page.clock.install();
      await page.clock.pauseAt(new Date(Date.now() + 1000));
      let projected = true;
      const reads: string[] = [];
      const delay = Promise.withResolvers<void>();
      await page.route('**/api/state', async route => {
        const view = route.request().headers()['ac-view'];
        reads.push(view);
        if (view !== 'board') return route.continue();
        await delay.promise;
        const response = await route.fetch();
        if (response.status() !== 200) return route.fulfill({ response });
        const board = await response.json();
        // Keep the actual server marker on the first answer and model an older record without one.
        for (const c of board.comments) {
          if (!projected || c.body === 'No role recorded') delete c.main_at_write;
        }
        return route.fulfill({ response, json: board });
      });
      const pending = page.locator('[data-decision]');
      const toggle = page.getByRole('button', { name: 'History', exact: true });
      if (width === 390) {
        await page.goto(`${f.origin}/agent-company/`);
        await page.getByLabel('Access key', { exact: true }).fill(f.token);
        await page.getByRole('button', { name: 'Connect', exact: true }).tap();
        await expect(page.getByText('No decision is waiting for you.')).toBeInViewport();
        await expect(toggle).toBeInViewport();
        expect(reads).toEqual(['first']);
        await page.screenshot({ path: info.outputPath('first-empty.png') });
        await toggle.tap();
        await expect(page.getByText('Loading the full board…')).toBeVisible();
        delay.resolve();
      } else {
        delay.resolve();
        await f.connect(page);
        await expect(pending).toHaveCount(1);
        await toggle.click();
      }
      const history = page.getByRole('region', { name: 'Decision history' });
      const entries = history.locator('details');
      await expect(entries).toHaveCount(5);
      await expect(entries.first()).toBeInViewport();
      expect(reads).toEqual(width === 390 ? ['first', 'board'] : ['board']);
      await page.screenshot({ path: info.outputPath(`opened-${width}.png`) });
      await expect(entries.first()).toContainText('Withdrawn by fixture-codex');
      await entries.first().locator('summary').click();
      await expect(history.getByText('Scheduled already.')).toBeVisible();
      await expect(entries.nth(1)).toContainText('Replaced by fixture-codex');
      // The source comment precedes the other thread's answer, but recognition closes the decision later.
      await expect(entries.nth(2)).toContainText('Keep the date?');
      await expect(entries.nth(2).locator('time')).toHaveAttribute('datetime', recognized.result.recognition.recorded_at);
      await expect(entries.nth(3)).toContainText('Legacy decision?');
      const filter = history.getByLabel('Decided by');
      await filter.selectOption('Commander');
      await expect(entries).toHaveCount(1);
      await entries.locator('summary').click();
      await expect(entries).toContainText('Answered by Commander');
      await expect(entries).toContainText(words);
      await expect(entries).toContainText('Keep · recorded by fixture-codex');
      await expect(entries).toContainText('The date was confirmed.');
      await filter.selectOption('Main');
      await expect(entries).toHaveCount(1);
      await entries.locator('summary').click();
      await expect(entries).toContainText('Answered by Main · fixture-codex');
      await expect(entries).toContainText('Keep the original');
      await expect(entries).toContainText('A record for next year.');
      await expect(entries.locator('time')).toHaveAttribute('datetime', f.show().comments.find(c => c.body === 'Keep the original')!.recorded_at);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      await page.screenshot({ path: info.outputPath(`history-${width}.png`) });
      const link = entries.getByRole('link');
      if (width === 390) await link.tap(); else await link.click();
      const closed = page.locator(`[data-decision-target="${own.key}"]`);
      await expect(closed).toBeInViewport();
      await expect(closed.locator('.grounds')).toBeVisible();
      await expect(closed.locator('[data-state="answered"]')).toBeVisible();
      await page.screenshot({ path: info.outputPath(`source-${width}.png`) });
      await expect(pending).toHaveCount(width === 390 ? 0 : 1);
      if (width !== 390) await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question: f.show().questions.find(q => q.current)!.id, reason: 'Resolved elsewhere.' });
      projected = false;
      await page.goto(`${f.origin}/agent-company/`);
      await expect(pending).toHaveCount(0);
      await toggle.click();
      await expect(entries).toHaveCount(width === 390 ? 5 : 6);
      await expect(filter.getByRole('option')).toHaveText(['All', 'Commander']);
      await expect(filter.getByRole('option', { name: 'Main', exact: true })).toHaveCount(0);
      await expect(entries.filter({ hasText: 'Keep the original' })).toHaveCount(1);
    } finally {
      await context.close();
      await f.close();
    }
  });
}

test('a History tap survives an unavailable board and refuses a partial response', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 844 });
    let attempt = 0;
    await page.route('**/api/state', async route => {
      const headers = route.request().headers();
      if (headers['ac-view'] !== 'board') return route.continue();
      if (++attempt === 1) return route.fulfill({ status: 503, json: {} });
      if (attempt === 2) return route.continue({ headers: { ...headers, 'ac-view': 'first' } });
      return route.continue();
    });
    await page.goto(`${f.origin}/agent-company/`);
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await page.getByRole('button', { name: 'History', exact: true }).click();
    const history = page.getByRole('region', { name: 'Decision history' });
    for (const message of ['Workspace unavailable (503)', 'Expected the full board.']) {
      await expect(page.locator('.first-read')).toContainText(message);
      await expect(history).toHaveCount(0);
      await page.getByRole('button', { name: 'Reconnect', exact: true }).click();
    }
    await expect(history).toBeInViewport();
    await expect(history).toContainText('No past decisions in this view.');
    expect(attempt).toBe(3);
  } finally { await f.close(); }
});
