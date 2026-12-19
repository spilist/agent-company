import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect } from '@playwright/test';
import { DatabaseSync } from 'node:sqlite';
import { Fixture } from './workspace-fixture.ts';

async function finishedTask(f: Fixture, page: import('@playwright/test').Page, body: string) {
  const original = await f.say(page, body);
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  await f.enroll();
  const source = f.show().comments.find(c => c.thread === original && c.body === body)!.source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: original, basis: f.thread(original).basis, mission: null, mission_revision: null, title: 'Recent work', intent: 'Keep the conversation readable.', source, reason: 'Interpret the original request.' })).result.object as string;
  const task = (await f.apply('fixture-codex', { operation: 'work', thread: original, basis: f.thread(original).basis, mission: goal, mission_revision: 1, title: 'Finish the thread', requirements: 'Keep the thread readable.', consumer: 'commander', session: 'fixture-codex' })).result.object as string;
  const take = await f.apply('fixture-codex', { operation: 'take', task, expected: f.thread(task).basis.task!.expected });
  await f.apply('fixture-codex', { operation: 'report', task, expected: f.thread(task).basis.task!.expected, sortie: take.result.key, summary: 'Ready.', evidence: [{ reference: 'fixture', observation: 'Delivered.' }] });
  await f.apply('commander', { operation: 'assess', task, expected: f.thread(task).basis.task!.expected, report: f.show().journal.tasks.find(t => t.id === task)!.latest_report!, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'fixture', observation: 'Counterexample: Hidden result.\nRuled out by reading the result.' }] });
  return { original, goal, task };
}

test('finished work folds by fact, reopens on a new post or commander share, and refuses stale seen writes', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const { goal, task } = await finishedTask(f, page, 'Open a conversation to finish.');
    const board = `${f.origin}/agent-company/ac/mission:${goal}`;
    const before = f.show();
    expect(f.thread(task).done).toBe(true);
    expect(f.thread(task).finished).toBe(true);
    expect(f.thread(task).commander_share).toBe(false);
    await page.goto(board);
    await expect(page.getByRole('button', { name: '✓ Done · Finish the thread', exact: true })).toBeVisible();
    await expect(page.locator(`article[data-thread="${task}"]`)).toHaveCount(0);
    // Header has no manual Done/Home buttons.
    await page.getByRole('button', { name: '✓ Done · Finish the thread', exact: true }).click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane).toBeVisible();
    await expect(pane.getByRole('button', { name: 'Done', exact: true })).toHaveCount(0);
    await expect(pane.getByRole('button', { name: 'Reopen' })).toHaveCount(0);
    await expect(pane.getByRole('button', { name: 'Home', exact: true })).toHaveCount(0);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();

    // A new post after completion reopens the completed conversation.
    await f.apply('fixture-codex', { operation: 'comment', thread: task, body: 'A new post after completion.' });
    expect(f.thread(task).done).toBe(false);
    await page.reload();
    const card = page.locator(`article[data-thread="${task}"]`);
    await expect(card).toBeVisible();
    await expect(page.getByRole('button', { name: '✓ Done · Finish the thread', exact: true })).toHaveCount(0);

    // Opening it records the current messages as seen; it folds again once nothing is newer.
    const seen = page.waitForResponse('**/api/conversation-fold');
    await card.locator('.note-content').click();
    expect((await seen).ok()).toBe(true);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await expect(page.getByRole('button', { name: '✓ Done · Finish the thread', exact: true })).toBeVisible();
    expect(f.thread(task).done).toBe(true);

    // A stale seen digest is refused with the same revision.
    const markedRevision = f.thread(task).fold_revision!;
    expect((await page.request.put(`${f.origin}/agent-company/api/conversation-fold`, {
      headers: { Authorization: `Bearer ${f.token}`, Origin: f.origin },
      data: { thread: task, revision: markedRevision, digest: '0'.repeat(64) }
    })).status()).toBe(409);

    // An amendment after the last seen messages also reopens the completed conversation.
    const newPost = f.show().comments.find(c => c.thread === task && c.body === 'A new post after completion.')!;
    await f.apply('fixture-codex', { operation: 'amend', thread: task, comment: newPost.id, body: 'An amended post after completion.' });
    expect(f.thread(task).done).toBe(false);

    // A commander question is commander share: the conversation stays visible.
    await f.apply('fixture-codex', { operation: 'question', thread: task, basis: f.thread(task).basis, body: 'Still decide this?', options: ['Yes', 'No'], respondent: 'commander', affects: [], supersedes: null });
    expect(f.thread(task).commander_share).toBe(true);
    expect(f.thread(task).done).toBe(false);
    await page.reload();
    await expect(page.locator(`article[data-thread="${task}"]`)).toBeVisible();
    await expect(page.getByRole('button', { name: '✓ Done · Finish the thread', exact: true })).toHaveCount(0);

    // Seen writes are commander-only and refuse a stale revision.
    const digest = f.thread(task).coverage.digest;
    const put = (revision: number, token: string) => page.request.put(`${f.origin}/agent-company/api/conversation-fold`, {
      headers: { Authorization: `Bearer ${token}`, Origin: f.origin }, data: { thread: task, revision, digest }
    });
    expect((await put(0, readFileSync(join(f.store, 'credentials/fixture-codex.key'), 'utf8').trim())).status()).toBe(403);
    expect((await put(0, f.token)).status()).toBe(409);

    // Completed work does not alter tasks, comments or message outcomes.
    const after = f.show();
    expect(after.journal.tasks.map(t => t.id)).toEqual(before.journal.tasks.map(t => t.id));
  } finally { await f.close(); }
});

test('Recent groups conversations I started apart from context replies, shows each utterance outcome, and folds finished threads', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const start = async (actor: string, body: string) => (await f.apply(actor, { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
    const first = await start('commander', 'First message');
    const second = await start('commander', 'Second message');
    await f.apply('commander', { operation: 'comment', thread: first, body: 'Third message' });
    await f.enroll();
    const reply = await f.apply('fixture-codex', { operation: 'comment', thread: first, body: 'Private agent preview' });
    void reply;
    const show = f.show();
    const firstComment = show.comments.find(c => c.body === 'First message')!;
    const agentReply = show.comments.find(c => c.body === 'Private agent preview')!;
    await f.apply('fixture-codex', { operation: 'message_outcome', thread: first, source: firstComment.id, kind: 'answered', reference: agentReply.id });
    const others = await start('fixture-codex', 'Agent started a topic');
    await f.apply('commander', { operation: 'comment', thread: others, body: 'Short answer in a context' });
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const recent = page.getByRole('region', { name: 'Recent conversations' });
    const opened = recent.getByRole('region', { name: 'Conversations started by you' });
    const replies = recent.getByRole('region', { name: 'Replies and decisions' });
    await expect(opened.locator(`[data-recent="${first}"]`)).toContainText('First message');
    await expect(opened.locator(`[data-recent="${first}"]`)).toContainText('Third message');
    await expect(opened.locator(`[data-recent="${first}"]`)).toContainText('Answered');
    await expect(opened.locator(`[data-recent="${first}"]`)).toContainText('Private agent preview');
    await expect(opened.locator(`[data-recent="${second}"]`)).toContainText('Second message');
    await expect(opened.locator(`[data-recent="${second}"]`)).toContainText('No outcome yet');
    await expect(replies.locator(`[data-recent="${others}"]`)).toContainText('Reply · Agent started a topic');
    await expect(replies.locator(`[data-recent="${others}"]`)).toContainText('Short answer in a context');
    await expect(replies.locator(`[data-recent="${others}"]`)).toContainText('No outcome yet');
    await expect(page.getByLabel('Find a conversation')).toBeVisible();
    await page.getByLabel('Find a conversation').fill('Private agent');
    await expect(page.getByLabel('Matching conversations')).toContainText('Private agent preview');
    await page.getByLabel('Find a conversation').fill('');
    await opened.locator(`[data-recent="${first}"]`).getByRole('link').click();
    const conversation = page.getByRole('complementary', { name: 'Selected conversation' });
    const original = conversation.getByRole('article', { name: 'Message from You', exact: true }).filter({ hasText: 'First message' });
    await expect(original.getByText('Answered', { exact: true })).toBeVisible();
  } finally { await f.close(); }
});


test('a newer agent post while a finished thread stays open refolds it after being read', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const { goal, task } = await finishedTask(f, page, 'Keep this finished thread open.');
    await page.goto(`${f.origin}/agent-company/ac/mission:${goal}`);
    await page.getByRole('button', { name: '✓ Done · Finish the thread', exact: true }).click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    const reader = page.waitForResponse('**/api/conversation-fold');
    await f.apply('fixture-codex', { operation: 'comment', thread: task, body: 'Agent post while the commander is watching.' });
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    expect((await reader).ok()).toBe(true);
    await expect.poll(() => f.thread(task).done).toBe(true);
    await expect(pane).toContainText('Agent post while the commander is watching.');
  } finally { await f.close(); }
});

test('an old controller notice in a commander-opened conversation is absent from the commander browser', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A commander-opened thread', session: 'fixture-codex' })).result.thread as string;
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    db.exec(`INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) SELECT 'premortem-hidden', '${thread}', 'controller', 'Goal premortem hidden notice', '2026-12-18T00:00:00.000Z', source, digest FROM workspace_comments WHERE thread='${thread}' LIMIT 1`);
    db.close();
    await page.setViewportSize({ width: 1280, height: 800 });
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    await expect(page.locator(`[data-recent="${thread}"]`)).toBeVisible();
    await expect(page.locator('body')).not.toContainText('Goal premortem hidden notice');
    await page.locator(`[data-recent="${thread}"]`).click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toContainText('A commander-opened thread');
    await expect(page.locator('body')).not.toContainText('Goal premortem hidden notice');
    expect(f.show().comments.some(c => c.id === 'premortem-hidden')).toBe(false);
  } finally { await f.close(); }
});
