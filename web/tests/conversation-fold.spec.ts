import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('Done follows the commander across browsers, never finishes work and rejects stale writes', async ({ browser }) => {
  const f = new Fixture();
  const a = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  const b = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    await f.connect(a);
    const thread = await f.say(a, 'Follow this conversation');
    const before = f.show();
    const message = before.comments[0];
    const digest = before.threads.find(t => t.id === thread)!.coverage.digest;
    const mark = (revision: number, token = f.token) => a.request.put(`${f.origin}/agent-company/api/conversation-fold`, {
      headers: { Authorization: `Bearer ${token}`, Origin: f.origin }, data: { thread, revision, digest, done: true }
    });
    expect((await mark(0, readFileSync(join(f.store, 'credentials/fixture-codex.key'), 'utf8').trim())).status()).toBe(403);
    await expect(a.getByRole('button', { name: /virtual keyboard/i })).toHaveCount(0);
    const done = a.getByRole('button', { name: 'Done', exact: true });
    // A poll started before the write must be followed by a fresh observation.
    let release = () => {}, started = () => {};
    const held = new Promise<void>(resolve => { release = resolve; });
    const polling = new Promise<void>(resolve => { started = resolve; });
    await a.route('**/api/state', async route => {
      const response = await route.fetch();
      started();
      await held;
      await route.fulfill({ response });
    }, { times: 1 });
    await a.evaluate(() => window.dispatchEvent(new Event('online')));
    await polling;
    const saved = a.waitForResponse('**/api/conversation-fold');
    await done.click();
    expect((await saved).ok()).toBe(true);
    release();
    await expect(a.getByRole('button', { name: 'Reopen' })).toBeVisible();
    await f.connect(b);
    await b.goto(a.url());
    const reopen = b.getByRole('button', { name: 'Reopen' });
    await expect(reopen).toBeVisible();
    await b.getByRole('button', { name: 'Close conversation' }).tap();
    await b.getByRole('button', { name: /Done · Follow this conversation/ }).tap();
    await reopen.tap();
    await expect(done).toBeVisible();
    expect((await mark(0)).status()).toBe(409);
    const after = f.show();
    expect(after.journal.tasks).toEqual(before.journal.tasks);
    expect(after.comments).toEqual(before.comments);
    expect(after.message_outcomes).toEqual(before.message_outcomes);
    await done.click();
    await expect(reopen).toBeVisible();
    await f.apply('commander', { operation: 'amend', thread, comment: message.id, body: 'Updated question' });
    await expect(done).toBeVisible();
    expect((await mark(3)).status()).toBe(409);
    await done.click();
    await expect(reopen).toBeVisible();
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'A new reply' });
    await expect(done).toBeVisible();
    await a.reload();
    await expect(done).toBeVisible();
  } finally { await a.close(); await b.close(); await f.close(); }
});

test('Recent uses only my last message per conversation and keeps global search separate', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const start = async (actor: string, body: string) => (await f.apply(actor, { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread;
    const first = await start('commander', 'First message');
    await start('commander', 'Second message');
    await f.apply('commander', { operation: 'comment', thread: first, body: 'Third message' });
    await f.apply('fixture-codex', { operation: 'comment', thread: first, body: 'Private agent preview' });
    await f.enroll();
    await start('fixture-codex', 'Agent only');
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    await expect(page.locator('[data-recent] b')).toHaveText(['Third message', 'Second message']);
    await expect(page.getByLabel('Recent conversations')).not.toContainText('agent');
    await page.getByLabel('Find a conversation').fill('Private agent');
    await expect(page.getByLabel('Matching conversations')).toContainText('Private agent preview');
  } finally { await f.close(); }
});
