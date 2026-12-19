import { readFileSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { join, resolve } from 'node:path';
import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
const binary = resolve('../target/debug/ac');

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
    await page.getByLabel('Find a conversation').fill('Private agent');
    await expect(page.getByLabel('Matching conversations')).toContainText('Private agent preview');
  } finally { await f.close(); }
});

test('Recent shows what I said to main in the terminal beside web posts, without deliveries', async ({ browser }) => {
  const f = new Fixture();
  const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Said on the web', session: 'fixture-codex' });
    await f.enroll();
    const row = (uuid: string, second: number, text: string, automated = false) => JSON.stringify({
      parentUuid: '00000000-0000-4000-8000-0000000000aa', isSidechain: false, promptId: '00000000-0000-4000-8000-0000000000bb', type: 'user',
      message: { role: 'user', content: text }, origin: automated ? { kind: 'task-notification', producer: 'session-task', runId: '0aaaaaaaa-00000000' } : { kind: 'human' },
      turnOrigin: automated ? 'task-notification' : 'human', uuid, timestamp: `2026-12-08T00:00:${String(second).padStart(2, '0')}.000Z`,
      userType: 'external', entrypoint: 'cli', cwd: '/work/project', sessionId: 'test-fixture-codex', version: '2.1.337', gitBranch: 'main',
    });
    const log = join(f.directory, 'main.jsonl');
    writeFileSync(log, [row('t1', 1, 'Say this in the terminal'), row('n1', 2, 'A delivery arrived', true)].join('\n') + '\n');
    execFileSync(binary, ['conversations', 'import', 'claude', f.store, log]);
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const terminal = page.locator('[data-recent-terminal]');
    await expect(terminal).toHaveCount(1);
    await expect(terminal.locator('b')).toHaveText('Terminal Say this in the terminal');
    await expect(terminal.locator('span')).toContainText('No goal linked');
    await expect(terminal.locator('i')).toHaveText('Terminal');
    const box = await terminal.locator('span').boundingBox();
    expect(box!.x + box!.width).toBeLessThanOrEqual(390);
    await expect(page.locator('[data-recent] b')).toHaveText(['Said on the web']);
    await expect(page.locator('[data-terminal-fresh]')).toContainText('Terminal words shown up to');
    await expect(page.getByText('A delivery arrived')).toHaveCount(0);
  } finally { await page.close(); await f.close(); }
});
