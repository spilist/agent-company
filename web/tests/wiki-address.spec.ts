import { test, expect } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

test('a decision, a page name and a source question lead to the exact publication or conversation', async ({ page, browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Record the installation plan.');
    await f.enroll();
    const ask = (target: string, ...args: string[]) => execFileSync('../target/debug/ac', ['workspace', 'ask', target, 'Proceed?', ...args], {
      env: { ...process.env, AC_WORKSPACE_ENDPOINT: f.origin + '/agent-company', AC_SESSION_CREDENTIAL: join(f.store, 'credentials/fixture-codex.key') },
    });
    const answer = async (body: string) => {
      const question = f.show().questions.at(-1)!;
      await f.apply('commander', { operation: 'answer', thread, question: question.id, basis: question.response_basis, body });
      return question.id;
    };
    ask(thread);
    const source = await answer('Only after a trial.');
    const title = '설치 계획 (v1.2+)';
    const publish = async (markdown: string) => {
      const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: f.thread(thread).basis, title, markdown, critique: { required: 0, reason: 'Routine fixture', exception: null } });
      return (await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest })).key as string;
    };
    const id = await publish('Reviewed instructions.\n\n' + 'Read this step.\n\n'.repeat(60));
    ask(thread);
    await answer('A later answer.');
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Read this first.' })).result.thread;
    await f.apply('fixture-codex', { operation: 'comment', thread: other, body: `See 「${title}」 today.` });
    ask(other, '--grounds', `Read 「${title}」 first.`);
    const root = f.origin + '/agent-company/';
    const url = root + '?wiki=' + id;
    const original = f.show().wiki.publications.find(p => p.id === id)!;
    const published = await readFile(join(f.store, original.path), 'utf8');
    const card = page.locator('[data-decision]');
    const link = card.getByRole('link', { name: 'Wiki · ' + title });
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      await page.goto(root);
      await link.click();
      await expect(page).toHaveURL(url);
      await page.reload();
      const article = page.getByRole('article', { name: 'Published conclusion' });
      await expect(article.getByRole('heading', { name: title })).toBeVisible();
      await expect(article).toContainText('Reviewed instructions.');
      expect((await article.boundingBox())!.width).toBeGreaterThan(width - 80);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width);
      await expect(article.getByText('Only after a trial.')).toHaveCount(1);
      await expect(article).not.toContainText('A later answer.');
      const download = article.getByRole('button', { name: 'Download Markdown ↗' });
      await download.scrollIntoViewIfNeeded();
      await expect(download).toBeInViewport();
      const [file] = await Promise.all([page.waitForEvent('download'), download.click()]);
      expect(await readFile(await file.path(), 'utf8')).toBe(published);
      await page.goBack();
      await card.getByRole('link', { name: 'Read grounds' }).click();
      await expect(page.locator('.message .prose a')).toHaveAttribute('href', '/agent-company/?wiki=' + id);
      await page.locator('.question').getByRole('link', { name: 'Wiki · ' + title }).click();
      await expect(page).toHaveURL(url);
      await article.getByRole('link', { name: 'Proceed?' }).click();
      await expect(page.locator(`[data-decision-target="${source}"]`)).toBeInViewport();
    }
    const fresh = await browser.newPage();
    await fresh.goto(url);
    await fresh.getByLabel('Access key', { exact: true }).fill(f.token);
    await fresh.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(fresh.locator('h1')).toHaveText(title);
    await fresh.close();

    const conflict = f.show();
    conflict.questions.at(-1)!.about = { kind: 'wiki', id: 'unavailable' };
    await page.route('**/api/state', route => route.fulfill({ json: conflict }));
    await page.goto(root);
    await expect(card).toContainText('Decision subject unavailable');
    await expect(link).toHaveCount(0);
    await page.unroute('**/api/state');

    const latest = await publish('<!-- The answers are the whole conclusion. -->');
    await page.goto(root);
    await expect(card).toContainText('Proceed?');
    await expect(link).toHaveCount(0);
    await page.getByRole('button', { name: 'Main links', exact: true }).click();
    await page.getByRole('region', { name: 'Main links' }).getByRole('link', { name: title, exact: true }).click();
    await expect(page).toHaveURL(root + '?wiki=' + latest);
    await expect(page.locator('.publication')).toContainText('A later answer.');
    await expect(page.locator('.publication')).not.toContainText('no longer matches');
    ask(other, '--about', 'wiki:' + id);
    await page.goto(root);
    await link.click();
    await expect(page.locator('.publication')).toContainText('Reviewed instructions.');
    await expect(page.locator('.publication')).not.toContainText('A later answer.');
    await page.evaluate(id => localStorage.setItem('ac.thread.mode.' + id, 'knowledge'), thread);
    ask(other, '--about', 'thread:' + thread);
    await page.goto(root);
    await card.getByRole('link', { name: /Conversation ·/ }).click();
    await expect(page.getByRole('region', { name: 'Conversation', exact: true })).toBeVisible();
    const snapshot = f.show();
    snapshot.wiki.publications.find(p => p.id === id)!.state = 'pending';
    await page.route('**/api/state', route => route.fulfill({ json: snapshot }));
    await page.goto(url);
    await expect(page.getByText('Published page not found.')).toBeVisible();
    await page.unroute('**/api/state');
    await writeFile(join(f.store, original.path), 'Changed content');
    await page.goto(url);
    await expect(page.locator('.publication')).toContainText('The file no longer matches');
    await expect(page.locator('.publication')).not.toContainText('Changed content');
    await page.goto(root + '?wiki=missing');
    await expect(page.getByText('Published page not found.')).toBeVisible();
  } finally { await f.close(); }
});
