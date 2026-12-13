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
      const ask = async (body: string) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body, options: ['Keep it'], respondent: 'commander', affects: [], supersedes: null })).key;
      const cards = page.locator('[data-decision]');
      const original = await ask('Which goals should we keep?');
      await expect(cards).toHaveCount(1);
      const href = await cards.locator('a.grounds').getAttribute('href');
      await f.apply('commander', { operation: 'request_mend', thread, question: original, reason: 'Focus on the schedule.' });
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Redo this decision: unrelated text' });
      await ask('Keep the daily schedule?');
      await expect(cards).toContainText('replaces an earlier decision');
      await expect(cards).toHaveCount(1);
      await page.screenshot({ path: info.outputPath(`replacement-${width}.png`) });
      await expect(cards.locator('button, textarea')).toHaveCount(0);
      await cards.getByRole('link', { name: 'Open decision' }).click();
      await expect(page.locator('.redone')).toContainText('Focus on the schedule.');
      await page.locator('[data-decision-target]').getByRole('button', { name: 'Keep it', exact: true }).click();
      await expect(cards).toHaveCount(0);
      await page.goto(new URL(href!, page.url()).href);
      const old = page.locator(`[data-decision-target="${original}"]`);
      await expect(old).toContainText('fixture-codex replaced this decision');
      await expect(page.locator('[data-state="answered"].question')).toBeVisible();
      await expect(old.locator('.question').getByRole('button')).toHaveCount(0);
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
      const question = await ask('Which tools should run?');
      const reason = 'Both tools can start automatically, as you clarified in the conversation.';
      await f.apply('fixture-codex', { operation: 'withdraw_question', thread, question, reason });
      await page.goto(new URL(href!.replace(original, question), page.url()).href);
      const closed = page.locator(`[data-decision-target="${question}"]`);
      await expect(closed).toContainText('Withdrawn by fixture-codex');
      await expect(closed).toContainText(reason);
      await expect(closed).toBeInViewport();
      await expect(closed.locator('.question').getByRole('button')).toHaveCount(0);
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
}
