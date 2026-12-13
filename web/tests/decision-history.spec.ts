import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

for (const width of [390, 1280]) {
  test(`read closed decisions by respondent on demand at ${width}px`, async ({ browser }, info) => {
    const f = new Fixture();
    const context = await browser.newContext({ viewport: { width, height: width === 390 ? 844 : 800 }, hasTouch: width === 390, isMobile: width === 390 });
    const page = await context.newPage();
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Planning', session: 'fixture-codex' })).result.thread;
      await f.enroll();
      const ask = (body: string, respondent = 'commander') => f.apply('fixture-codex', {
        operation: 'question', thread, basis: f.thread(thread).basis, body, respondent, options: ['Keep'], grounds: 'A record for next year.', affects: [], supersedes: null,
      });
      const own = await ask('Archive the report?', 'fixture-codex');
      await f.apply('fixture-codex', { operation: 'answer', thread, question: own.key, basis: own.result.response_basis, body: 'Keep the original' });
      const unknown = await ask('Legacy decision?', 'fixture-codex');
      await f.apply('fixture-codex', { operation: 'answer', thread, question: unknown.key, basis: unknown.result.response_basis, body: 'No role recorded' });
      const human = await ask('Keep the date?');
      const words = 'Leave the date alone.';
      await f.apply('commander', { operation: 'comment', thread, body: words });
      const comment = f.show().comments.find(c => c.body === words)!;
      await f.apply('fixture-codex', { operation: 'recognize_answer', thread, question: human.key, basis: f.thread(thread).basis, comment: comment.id, digest: comment.source.snapshot, choice: 'Keep', rationale: 'The date was confirmed.' });
      await ask('Original schedule?');
      const replacement = await ask('New schedule?');
      await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question: replacement.key, reason: 'Scheduled already.' });
      await ask('Still pending?');

      let projected = true;
      let extraReads = 0;
      await page.route('**/api/state', async route => {
        if (route.request().headers()['ac-view'] !== 'board') {
          extraReads++;
          return route.continue();
        }
        const response = await route.fetch();
        if (response.status() !== 200) return route.fulfill({ response });
        const board = await response.json();
        // Model the optional projection and an older answer from the same respondent.
        for (const c of board.comments) {
          if (projected && c.body === 'Keep the original') c.main_at_write = true;
          else delete c.main_at_write;
        }
        return route.fulfill({ response, json: board });
      });
      await f.connect(page);
      const pending = page.locator('[data-decision]');
      await expect(pending).toHaveCount(1);
      const toggle = page.getByRole('button', { name: 'History', exact: true });
      await toggle.click();
      const history = page.getByRole('region', { name: 'Decision history' });
      const entries = history.locator('details');
      await expect(entries).toHaveCount(5);
      await expect(entries.first()).toContainText('Withdrawn by fixture-codex');
      await entries.first().locator('summary').click();
      await expect(history.getByText('Scheduled already.')).toBeVisible();
      await expect(entries.nth(1)).toContainText('Replaced by fixture-codex');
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
      expect(extraReads).toBe(0);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      await page.screenshot({ path: info.outputPath(`history-${width}.png`) });
      const link = entries.getByRole('link');
      if (width === 390) await link.tap(); else await link.click();
      const closed = page.locator(`[data-decision-target="${own.key}"]`);
      await expect(closed).toBeInViewport();
      await expect(closed.locator('.grounds')).toBeVisible();
      await expect(closed.locator('[data-state="answered"]')).toBeVisible();
      await expect(pending).toHaveCount(1);
      await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question: f.show().questions.find(q => q.current)!.id, reason: 'Resolved elsewhere.' });
      projected = false;
      await page.goto(`${f.origin}/agent-company/`);
      await expect(pending).toHaveCount(0);
      await toggle.click();
      await expect(entries).toHaveCount(6);
      await expect(filter.getByRole('option', { name: 'Main', exact: true })).toHaveCount(0);
      await expect(entries.filter({ hasText: 'Keep the original' })).toHaveCount(1);
      expect(extraReads).toBe(0);
    } finally {
      await context.close();
      await f.close();
    }
  });
}
