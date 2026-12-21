import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
const binary = resolve('../target/debug/ac');
import { outcomeHandled } from '../src/compose.generated.ts';
import { messageHandling } from '../src/outcomes.ts';
import type { Workspace } from '../src/workspace.ts';

async function finishedTask(f: Fixture, page: import('@playwright/test').Page, body: string) {
  const original = await f.say(page, body);
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  await f.enroll();
  const source = (await f.state()).comments.find(c => c.thread === original && c.body === body)!.source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: original, basis: (await f.thread(original)).basis, mission: null, mission_revision: null, title: 'Recent work', intent: 'Keep the conversation readable.', source, reason: 'Interpret the original request.' })).result.object as string;
  const task = (await f.apply('fixture-codex', { operation: 'work', thread: original, basis: (await f.thread(original)).basis, mission: goal, mission_revision: 1, title: 'Finish the thread', requirements: 'Keep the thread readable.', consumer: 'commander', session: 'fixture-codex' })).result.object as string;
  const take = await f.apply('fixture-codex', { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected });
  await f.apply('fixture-codex', { operation: 'report', task, expected: (await f.thread(task)).basis.task!.expected, sortie: take.result.key, summary: 'Ready.', evidence: [{ reference: 'fixture', observation: 'Delivered.' }] });
  await f.apply('commander', { operation: 'assess', task, expected: (await f.thread(task)).basis.task!.expected, report: (await f.state()).journal.tasks.find(t => t.id === task)!.latest_report!, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'fixture', observation: 'Counterexample: Hidden result.\nRuled out by reading the result.' }] });
  return { original, goal, task };
}

test('finished work folds by fact, reopens on a new post or commander share, and refuses stale seen writes', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const { goal, task } = await finishedTask(f, page, 'Open a conversation to finish.');
    const board = `${f.origin}/agent-company/ac/mission:${goal}`;
    const before = await f.state();
    expect((await f.thread(task)).done).toBe(true);
    expect((await f.thread(task)).finished).toBe(true);
    expect((await f.thread(task)).commander_share).toBe(false);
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
    expect((await f.thread(task)).done).toBe(false);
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
    expect((await f.thread(task)).done).toBe(true);

    // A stale seen digest is refused with the same revision.
    const markedRevision = (await f.thread(task)).fold_revision!;
    expect((await page.request.put(`${f.origin}/agent-company/api/conversation-fold`, {
      headers: { Authorization: `Bearer ${f.token}`, Origin: f.origin },
      data: { thread: task, revision: markedRevision, digest: '0'.repeat(64) }
    })).status()).toBe(409);

    // An amendment after the last seen messages also reopens the completed conversation.
    const newPost = (await f.state()).comments.find(c => c.thread === task && c.body === 'A new post after completion.')!;
    await f.apply('fixture-codex', { operation: 'amend', thread: task, comment: newPost.id, body: 'An amended post after completion.' });
    expect((await f.thread(task)).done).toBe(false);

    // A commander question is commander share: the conversation stays visible.
    await f.apply('fixture-codex', { operation: 'question', thread: task, basis: (await f.thread(task)).basis, body: 'Still decide this?', options: ['Yes', 'No'], respondent: 'commander', affects: [], supersedes: null });
    expect((await f.thread(task)).commander_share).toBe(true);
    expect((await f.thread(task)).done).toBe(false);
    await page.reload();
    await expect(page.locator(`article[data-thread="${task}"]`)).toBeVisible();
    await expect(page.getByRole('button', { name: '✓ Done · Finish the thread', exact: true })).toHaveCount(0);

    // Seen writes are commander-only and refuse a stale revision.
    const digest = (await f.thread(task)).coverage.digest;
    const put = (revision: number, token: string) => page.request.put(`${f.origin}/agent-company/api/conversation-fold`, {
      headers: { Authorization: `Bearer ${token}`, Origin: f.origin }, data: { thread: task, revision, digest }
    });
    expect((await put(0, readFileSync(join(f.store, 'credentials/fixture-codex.key'), 'utf8').trim())).status()).toBe(403);
    expect((await put(0, f.token)).status()).toBe(409);

    // Completed work does not alter tasks, comments or message outcomes.
    const after = await f.state();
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
    const show = await f.state();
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
    await expect(terminal.locator('span')).toContainText('No outcome record found');
    await expect(terminal.locator('i')).toHaveText('Terminal');
    const box = await terminal.locator('span').boundingBox();
    expect(box!.x + box!.width).toBeLessThanOrEqual(390);
    await expect(page.locator('[data-recent]')).toHaveCount(1);
    await expect(page.locator('[data-recent]')).toContainText('Said on the web');
    await expect(page.locator('[data-terminal-fresh]')).toContainText('Terminal words shown up to');
    await expect(page.getByText('A delivery arrived')).toHaveCount(0);
  } finally { await page.close(); await f.close(); }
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
    await expect.poll(async () => (await f.thread(task)).done).toBe(true);
    await expect(pane).toContainText('Agent post while the commander is watching.');
  } finally { await f.close(); }
});

test('dedicated HTTP statements reach Recent and the main hook with only their own replies', async ({ page }, info) => {
  test.setTimeout(60000);
  const f = new Fixture();
  await f.start();
  const key = (actor: string) => join(f.store, 'credentials', actor + '.key');
  const token = join(f.directory, 'relay.token');
  const conversation = 'example/dedicated';
  const serve = async (thread: string, id?: string) => {
    const env = { ...process.env };
    if (id) env.AC_MCP_CONVERSATION = id;
    else delete env.AC_MCP_CONVERSATION;
    const child = spawn(resolve('../target/debug/ac'), ['workspace', 'mcp-http', '127.0.0.1:0', token, f.origin + '/agent-company', key('fixture-claude'), thread, 'write'], { env });
    const lines = createInterface({ input: child.stdout });
    const [line] = await once(lines, 'line');
    const url = line.split(' ')[3];
    const call = async (args: object, name = 'record_statement') => {
      const res = await fetch(url, { method: 'POST', headers: { Authorization: 'Bearer ' + readFileSync(token, 'utf8').trim(), 'Content-Type': 'application/json' },
        body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }) });
      return (await res.json()).result;
    };
    return { call, stop: () => child.kill() };
  };
  const stops: (() => void)[] = [];
  try {
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Relay checks', session: null })).result.thread;
    await f.enroll();
    const old = await serve(thread);
    stops.push(old.stop);
    const legacy = { conversation, event: 'legacy', revision: '1', text: 'Old evidence' };
    expect((await old.call(legacy)).isError).toBe(false);
    const { call, stop } = await serve(thread, conversation);
    stops.push(stop);
    const original = { conversation, event: 'one', revision: '1', role: 'user', text: 'Check the map.\n\nKeep the legend.' };
    expect((await call({}, 'status')).content[0].text).toContain('Unconfirmed for unsent');
    for (const change of [legacy, { role: 'assistant' }, { role: 'quote' }, { conversation: 'example/other' }, { event: '' }]) {
      expect((await call({ ...original, ...change })).content[0].text).toContain('Unconfirmed');
    }
    const before = await f.state();
    expect(before.comments).toHaveLength(2);
    const owedLegacy = before.owed_replies?.filter(r => r.actor === 'fixture-claude') ?? [];
    expect(owedLegacy).toHaveLength(1);
    expect(owedLegacy[0].body).toContain('Unverified user quote relayed by a session');
    expect(before.comments.filter(c => c.relay)).toHaveLength(0);
    const corrected = { ...original, revision: 'edit', previous_revision: '1', text: 'Correction. Keep both legends.' };
    const receipt = await call(original);
    expect(receipt.isError).toBe(false);
    expect(await call(original)).toEqual(receipt);
    expect((await call({ ...original, event: 'two' })).isError).toBe(false);
    expect((await call({ ...original, revision: '2', text: 'Unknown ordering' })).isError).toBe(true);
    const change = await call(corrected);
    expect(change.isError).toBe(false);
    expect(await call(original)).toEqual(receipt);
    expect(await call(corrected)).toEqual(change);
    const state = await f.state();
    const statements = state.comments.filter(c => c.relay);
    expect(statements.map(c => c.relay?.text)).toEqual([corrected.text, original.text]);
    const [one, two] = statements;
    expect(one.amended?.original).toContain(original.text);
    expect(one.body).toContain(corrected.text);
    const hook = await fetch(f.origin + '/agent-company/api/hook-replies', { method: 'POST', headers: { Authorization: 'Bearer ' + readFileSync(key('fixture-codex'), 'utf8').trim(), 'Content-Type': 'application/json' },
      body: JSON.stringify({ session: 'test-fixture-codex', peer_replies: true }) });
    const { owed } = await hook.json();
    const pending = owed.filter((r: { actor: string; comment: string }) => r.actor === 'fixture-claude' && r.comment !== owedLegacy[0].comment);
    expect(pending.map((r: { comment: string }) => r.comment).sort()).toEqual([one.id, two.id].sort());
    const first = pending.find((r: { comment: string }) => r.comment === one.id);
    expect(first.digest).toBe(one.amended!.digest);
    expect(first.body).toContain(corrected.text);
    expect(first.body).not.toContain(original.text);
    await f.apply('fixture-claude', { operation: 'comment', thread, body: 'Unrelated chatter' });
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Map checked', in_reply_to: one.id, reply_digest: first.digest });
    const other = await serve(thread, 'example/other');
    stops.push(other.stop);
    expect((await other.call({ ...original, conversation: 'example/other' })).isError).toBe(false);
    const evidence = JSON.parse((await call({}, 'evidence')).content[0].text);
    expect(evidence.map((r: { id: string }) => r.id)).toEqual(statements.map(c => c.id));
    expect(evidence[0].outcomes[0].reply.body).toBe('Map checked');
    expect(evidence[1].outcomes).toEqual([]);
    const proposal = { key: 'map', title: 'Publish the map', intent: 'Explain each route' };
    const posted = await old.call(proposal, 'propose_goal');
    expect(posted.isError).toBe(false);
    expect(await old.call(proposal, 'propose_goal')).toEqual(posted);
    const goal = (await f.state()).comments.find(c => c.body.startsWith('Session goal proposal'))!;
    await f.apply('fixture-claude', { operation: 'comment', thread, body: goal.body, request_reply: true });
    await page.setViewportSize({ width: 390, height: 844 });
    const compact = page.waitForResponse(r => r.request().headers()['ac-view'] === 'first');
    await f.openAuthenticated(page);
    const initial = await (await compact).json();
    expect(initial).not.toHaveProperty('owed_replies');
    expect(initial.goal_proposals).toEqual([{
      thread, comment: goal.id, session: 'fixture-codex', goal_proposal: { title: proposal.title, intent: proposal.intent },
    }]);
    await expect(page.getByRole('button', { name: 'Open goals and conversations' })).toBeVisible();
    const decision = page.locator('[data-goal-proposal]');
    await expect(decision).toHaveCount(1);
    await expect(decision).toHaveAttribute('data-goal-proposal', goal.id);
    await expect(decision).toContainText('Main decision · fixture-codex');
    await expect(decision).toContainText(proposal.title);
    await expect(decision).toContainText(proposal.intent);
    await page.screenshot({ path: info.outputPath('proposal-390.png') });
    await decision.getByRole('link').click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toContainText('Relay checks');
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await page.setViewportSize({ width: 1280, height: 844 });
    await expect(decision).toBeVisible();
    await page.screenshot({ path: info.outputPath('proposal-1280.png') });
    await expect(page.locator(`[data-owed="${goal.id}"]`)).toHaveCount(0);
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Already planned', in_reply_to: goal.id, reply_digest: goal.source.snapshot });
    await expect(decision).toHaveCount(0);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const relays = page.getByRole('region', { name: 'Unverified relays' });
    await expect(relays.locator('[data-relay]')).toHaveCount(3);
    await expect(relays.locator(`[data-relay="${one.id}"]`)).toContainText('Map checked');
    await expect(relays.locator(`[data-relay="${two.id}"]`)).toContainText('Reply due from fixture-codex');
    await expect(relays.locator(`[data-relay="${two.id}"]`)).not.toContainText('Map checked');
    await expect(relays).not.toContainText('Unrelated chatter');
    await expect(page.locator(`[data-recent="${thread}"]`)).not.toContainText('Map checked');
    const edited = relays.locator(`[data-relay="${one.id}"]`);
    await expect(edited).toContainText(corrected.text);
    await expect(edited.locator('time')).toHaveAttribute('datetime', one.amended!.at);
    await expect(edited).not.toContainText('Check the map');
    expect((await call({ ...corrected, previous_revision: 'edit', revision: 'A', text: 'Read the final legend.' })).isError).toBe(false);
    await expect(edited).toContainText('Read the final legend.');
    await expect(relays.locator('[data-relay]').first()).toHaveAttribute('data-relay', one.id);
    await expect(edited).toContainText('Reply due from fixture-codex');
    await expect(edited).not.toContainText('Map checked');
    await expect(relays.locator('[data-relay]')).toHaveCount(3);
    const latest = JSON.parse((await call({}, 'evidence')).content[0].text);
    expect(latest[0].outcomes).toEqual([]);
    expect(latest[0].relay.revision).toBe('A');
    expect((await call({ ...corrected, previous_revision: '1', revision: 'late' })).isError).toBe(true);
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Final legend checked', in_reply_to: one.id, reply_digest: latest[0].amended.digest });
    await expect(edited).toContainText('Final legend checked');
    expect(JSON.parse((await call({}, 'evidence')).content[0].text)[0].outcomes).toHaveLength(1);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 844 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
      await page.screenshot({ path: info.outputPath(`relay-${width}.png`) });
    }
    await f.stop();
    expect((await call({ ...original, event: 'offline' })).content[0].text).toContain('Unconfirmed');
  } finally {
    for (const stop of stops) stop();
    await f.close();
  }
});

test('a prepared update waits for a visible Conversation before folding finished work', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const { goal, task } = await finishedTask(f, page, 'Keep the finished thread safe while hidden.');
    const view = await f.state();
    const board = view.boards.list.find(b => b.threads.includes(task));
    const path = '/agent-company/' + [...(board?.repository ? [board.repository] : []), board?.key ?? 'other', task].map(encodeURIComponent).join('/');
    await page.goto(`${f.origin}/agent-company/ac/mission:${goal}`);
    await page.getByRole('button', { name: '✓ Done · Finish the thread', exact: true }).click();
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane).toBeVisible();
    await page.evaluate(async () => { await navigator.serviceWorker.register('/agent-company/sw.js', { scope: '/agent-company/' }); await navigator.serviceWorker.ready; });
    let folds = 0;
    page.on('request', request => { if (request.method() === 'PUT' && request.url().endsWith('/api/conversation-fold')) folds++; });
    const prepare = async (body: string) => {
      await f.apply('fixture-codex', { operation: 'comment', thread: task, body });
      const read = page.waitForResponse(response => response.url().endsWith('/api/state') && response.status() === 200);
      await page.evaluate(target => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type: 'ac-push-prepare', url: target } })), f.origin + path);
      await read;
    };
    await f.apply('fixture-codex', { operation: 'comment', thread: task, body: 'Agent post while hidden' });
    await page.evaluate(() => { Object.defineProperty(document, 'hidden', { configurable: true, get: () => true }); });
    const read = page.waitForResponse(response => response.url().endsWith('/api/state') && response.status() === 200);
    await page.evaluate(target => navigator.serviceWorker.dispatchEvent(new MessageEvent('message', { data: { type: 'ac-push-prepare', url: target } })), f.origin + path);
    await read; await new Promise(resolve => setTimeout(resolve, 100));
    expect(folds).toBe(0);
    expect((await f.thread(task)).done).toBe(false);
    await page.evaluate(() => { Reflect.deleteProperty(document, 'hidden'); document.dispatchEvent(new Event('visibilitychange')); });
    await expect.poll(() => folds).toBe(1);
    await expect.poll(async () => (await f.thread(task)).done).toBe(true);
    await pane.getByRole('button', { name: 'Knowledge', exact: true }).click();
    await expect(pane.getByRole('region', { name: 'Wiki conclusions' })).toBeVisible();
    await prepare('Agent post while reading Knowledge');
    await new Promise(resolve => setTimeout(resolve, 100));
    expect(folds).toBe(1);
    expect((await f.thread(task)).done).toBe(false);
    const folded = page.waitForResponse(response => response.request().method() === 'PUT' && response.url().endsWith('/api/conversation-fold'));
    await pane.getByRole('button', { name: 'Conversation', exact: true }).click();
    await folded;
    await expect.poll(async () => (await f.thread(task)).done).toBe(true);
  } finally { await f.close(); }
});
test('Recent pairs each answer with its remark, distinguishes work and declined, and folds ordinary completed threads on a phone', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    const start = async (actor: string, body: string) => (await f.apply(actor, { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
    const recent = async () => {
      await page.reload();
      await page.getByRole('button', { name: 'Recent', exact: true }).click();
      await expect(page.getByRole('region', { name: 'Recent conversations' })).toBeVisible();
    };
    const first = await start('commander', 'First ask');
    await f.enroll();
    const firstId = (await f.state()).comments.find(c => c.thread === first && c.body === 'First ask')!.id;
    await f.apply('fixture-codex', { operation: 'comment', thread: first, in_reply_to: firstId, body: 'First answer' });
    const second = await f.apply('commander', { operation: 'comment', thread: first, body: 'Second ask' });
    const secondId = second.result.comment as string;
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    let card = page.locator(`[data-recent="${first}"]`);
    let firstRow = card.locator(`[data-said="${firstId}"]`);
    let secondRow = card.locator(`[data-said="${secondId}"]`);
    await expect(firstRow).toContainText('Answered');
    await expect(firstRow).toContainText('First answer');
    await expect(secondRow).toContainText('No outcome yet');
    await expect(secondRow).not.toContainText('First answer');
    await expect(firstRow).not.toContainText('Second ask');
    await f.apply('fixture-codex', { operation: 'comment', thread: first, in_reply_to: secondId, body: 'Second answer' });
    await recent();
    const opened = page.getByRole('region', { name: 'Conversations started by you' });
    await expect(opened.locator(`[data-recent="${first}"]`)).toHaveCount(0);
    await page.locator('details.finished summary').click();
    card = page.locator(`[data-recent="${first}"]`);
    await expect(card).toContainText('Second ask');
    await expect(card).toContainText('Second answer');
    await page.locator('details.finished summary').click();
    await page.getByLabel('Find a conversation').fill('Second answer');
    await expect(page.getByLabel('Matching conversations')).toContainText('First ask');
    await page.getByLabel('Find a conversation').fill('');
    await f.apply('commander', { operation: 'comment', thread: first, body: 'Third ask' });
    await recent();
    await expect(opened.locator(`[data-recent="${first}"]`)).toContainText('Third ask');
    await expect(opened.locator(`[data-recent="${first}"] [data-said="${secondId}"]`)).toContainText('Second answer');

    const ackThread = await start('commander', 'Ack ask');
    await f.apply('fixture-codex', { operation: 'comment', thread: ackThread, body: 'Acknowledged; answer follows' });
    await f.apply('fixture-codex', { operation: 'comment', thread: ackThread, body: 'Actual detailed answer' });
    await f.apply('commander', { operation: 'comment', thread: ackThread, body: 'Follow-up ask' });
    await recent();
    card = page.locator(`[data-recent="${ackThread}"]`);
    await expect(card).not.toContainText('Acknowledged; answer follows');
    await expect(card).not.toContainText('Actual detailed answer');

    const workThread = await start('commander', 'Work ask');
    const workRequest = (await f.state()).comments.find(c => c.thread === workThread && c.body === 'Work ask')!;
    const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: workThread, basis: (await f.thread(workThread)).basis, mission: null, mission_revision: null, title: 'Recent work', intent: 'Show work state.', source: workRequest.source, reason: 'Interpret the ask.' })).result.object as string;
    const task = (await f.apply('fixture-codex', { operation: 'work', thread: workThread, basis: (await f.thread(workThread)).basis, mission: goal, mission_revision: 1, title: 'Running task', requirements: 'Show remaining work.', consumer: 'fixture-codex', session: 'fixture-codex', in_reply_to: workRequest.id })).result.object as string;
    const take = await f.apply('fixture-codex', { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected });
    await recent();
    card = page.locator(`[data-recent="${workThread}"]`);
    await expect(card).toContainText('Work · In progress');
    await expect(card).toContainText('Running task');
    await f.apply('commander', { operation: 'amend', thread: workThread, comment: workRequest.id, body: 'Edited work ask' });
    await f.apply('fixture-codex', { operation: 'comment', thread: workThread, body: 'Current answer', in_reply_to: workRequest.id });
    await recent();
    const edited = opened.locator(`[data-said="${workRequest.id}"]`);
    await expect(edited).toHaveAttribute('data-handled', 'false');
    await expect(edited).toContainText('Earlier text · Work · In progress');
    await expect(edited).toContainText('Current answer');
    await edited.screenshot({ path: info.outputPath('edited-work-390.png') });
    const report = await f.apply('fixture-codex', { operation: 'report', task, expected: (await f.thread(task)).basis.task!.expected, sortie: take.result.key, summary: 'Ready.', evidence: [{ reference: 'fixture', observation: 'Delivered.' }] });
    expect((await f.thread(workThread)).done).toBe(false);
    await f.apply('fixture-codex', { operation: 'assess', task, expected: (await f.thread(task)).basis.task!.expected, report: report.result.key, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'fixture', observation: 'Counterexample: Running work hidden.\nRuled out by reading the task phase.' }] });
    await recent();
    await expect(opened.locator(`[data-recent="${workThread}"]`)).toHaveCount(0);
    await page.locator('details.finished summary').click();
    card = page.locator(`[data-recent="${workThread}"]`);
    await expect(card).toContainText('Earlier text · Work · Complete');
    await page.locator('details.finished summary').click();

    const openedTask = (await f.apply('commander', { operation: 'open', title: 'Opened task', body: 'Opening request', requirements: 'Complete it.', session: 'fixture-codex', consumer: 'fixture-codex' })).result.object as string;
    const openTake = await f.apply('fixture-codex', { operation: 'take', task: openedTask, expected: (await f.thread(openedTask)).basis.task!.expected });
    const openReport = await f.apply('fixture-codex', { operation: 'report', task: openedTask, expected: (await f.thread(openedTask)).basis.task!.expected, sortie: openTake.result.key, summary: 'Ready.', evidence: [{ reference: 'fixture', observation: 'Delivered.' }] });
    await f.apply('fixture-codex', { operation: 'assess', task: openedTask, expected: (await f.thread(openedTask)).basis.task!.expected, report: openReport.result.key, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'fixture', observation: 'Counterexample: Opening shows no outcome.\nRuled out by reading the task phase.' }] });
    await recent();
    await page.locator('details.finished summary').click();
    card = page.locator(`[data-recent="${openedTask}"]`);
    await expect(card).toContainText('Work · Complete');
    await expect(card).not.toContainText('No outcome yet');
    const legacyThread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'task', id: openedTask }, body: 'Legacy opening request', session: 'fixture-codex' })).result.thread as string;
    expect(legacyThread).not.toBe(openedTask);
    await recent();
    await expect(opened.locator(`[data-recent="${legacyThread}"]`)).toContainText('No outcome yet');

    const declinedThread = await start('commander', 'Decline ask');
    const declinedRequest = (await f.state()).comments.find(c => c.thread === declinedThread && c.body === 'Decline ask')!;
    await f.apply('fixture-codex', { operation: 'comment', thread: declinedThread, body: 'Not doing that.', in_reply_to: declinedRequest.id, outcome: 'declined', reason: 'Outside scope.' });
    await f.apply('commander', { operation: 'comment', thread: declinedThread, body: 'Still open ask' });
    const editedThread = await start('commander', 'Original ask');
    const editedRequest = (await f.state()).comments.find(c => c.thread === editedThread && c.body === 'Original ask')!;
    const answer = await f.apply('fixture-codex', { operation: 'comment', thread: editedThread, body: 'Answer before edit' });
    await f.apply('fixture-codex', { operation: 'message_outcome', thread: editedThread, source: editedRequest.id, kind: 'answered', reference: answer.result.comment });
    await f.apply('commander', { operation: 'amend', thread: editedThread, comment: editedRequest.id, body: 'Edited ask' });
    const decisionThread = await start('fixture-codex', 'Agent started decision');
    const asked = await f.apply('fixture-codex', { operation: 'question', thread: decisionThread, basis: (await f.thread(decisionThread)).basis, body: 'Choose a road?', options: ['A', 'B'], respondent: 'commander', affects: [], supersedes: null });
    await f.apply('commander', { operation: 'answer', thread: decisionThread, question: asked.result.id, basis: asked.result.response_basis, body: 'A' });
    await recent();
    card = page.locator(`[data-recent="${declinedThread}"]`);
    await expect(card).toContainText('Declined');
    await expect(card).toContainText('Outside scope.');
    await expect(card).toContainText('Still open ask');
    const editedRow = page.locator(`[data-recent="${editedThread}"] [data-said="${editedRequest.id}"]`);
    await expect(editedRow).toContainText('Edited');
    await expect(editedRow).toContainText('Earlier text · Answered');
    await expect(editedRow).toContainText('Answer before edit');
    await expect(editedRow).toContainText('No outcome yet');
    await expect(editedRow.locator('.outcome-badge[data-tone="earlier"]')).toHaveCount(1);
    await page.locator('details.finished summary').click();
    card = page.locator(`[data-recent="${decisionThread}"]`);
    await expect(card).toContainText('Decision');
    await expect(card).not.toContainText('No outcome yet');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    await page.screenshot({ path: info.outputPath('recent-390.png') });
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.screenshot({ path: info.outputPath('recent-1280.png') });
  } finally { await f.close(); }
});

test('an open promise against a decision answer keeps the conversation unfolded until it closes', async ({ page }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Seed message', session: 'fixture-codex' });
    await f.enroll();
    const thread = (await f.apply('fixture-codex', { operation: 'discuss', target: { kind: 'main' }, body: 'Agent started decision with promise', session: 'fixture-codex' })).result.thread as string;
    const asked = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Choose a road?', options: ['A', 'B'], respondent: 'commander', affects: [], supersedes: null });
    const answer = await f.apply('commander', { operation: 'answer', thread, question: asked.result.id, basis: asked.result.response_basis, body: 'A' });
    const answerId = answer.result.answer as string;
    const promise = await f.apply('fixture-codex', { operation: 'promise', thread, source: answerId, body: 'Deliver A tomorrow.', deadline: '2099-01-01T00:00:00Z' });
    expect((await f.thread(thread)).finished).toBe(false);
    expect((await f.thread(thread)).done).toBe(false);
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    let card = page.locator(`[data-recent="${thread}"]`);
    await expect(card).toBeVisible();
    const row = card.locator(`[data-said="${answerId}"]`);
    await expect(row).toContainText('Decision');
    await expect(row).toContainText('Promise · open');
    await expect(row).toContainText('Deliver A tomorrow.');
    await f.apply('fixture-codex', { operation: 'resolve_promise', thread, promise: promise.result.promise, evidence: null, reason: 'No longer needed.' });
    expect((await f.thread(thread)).finished).toBe(true);
    expect((await f.thread(thread)).done).toBe(true);
    await page.reload();
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    await expect(page.locator(`details.finished [data-recent="${thread}"]`)).toHaveCount(1);
    await page.locator('details.finished summary').click();
    card = page.locator(`[data-recent="${thread}"]`);
    await expect(card).toContainText('Decision');
    await expect(card).not.toContainText('Promise · open');
  } finally { await f.close(); }
});

test('an amended request marks a linked old outcome Earlier text while an untargeted post stays an ordinary message', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Original request', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const request = (await f.state()).comments.find(c => c.thread === thread && c.body === 'Original request')!;
    const answer = await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Answer before edit' });
    await f.apply('fixture-codex', { operation: 'message_outcome', thread, source: request.id, kind: 'answered', reference: answer.result.comment });
    await f.apply('commander', { operation: 'amend', thread, comment: request.id, body: 'Amended request' });
    const untargeted = await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Untargeted note after edit' });
    expect((await f.thread(thread)).finished).toBe(false);
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const row = page.locator(`[data-recent="${thread}"] [data-said="${request.id}"]`);
    await expect(row).toContainText('Edited');
    await expect(row).toContainText('Earlier text · Answered');
    await expect(row).toContainText('Answer before edit');
    await expect(row).toContainText('No outcome yet');
    await expect(page.locator(`[data-recent="${thread}"]`)).not.toContainText('Untargeted note after edit');
    await page.locator(`[data-recent="${thread}"]`).getByRole('link').click();
    const conversation = page.getByRole('complementary', { name: 'Selected conversation' });
    const ordinary = conversation.locator(`[data-entry="message:${untargeted.result.comment}"]`);
    await expect(ordinary).toContainText('Untargeted note after edit');
    await expect(ordinary.locator('[data-outcome-detail]')).toHaveCount(0);
  } finally { await f.close(); }
});

test('an old open promise stays visible and unfinished after the amended request gets a current answer', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Original request', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const request = (await f.state()).comments.find(c => c.thread === thread && c.body === 'Original request')!;
    const promise = await f.apply('fixture-codex', { operation: 'promise', thread, source: request.id, body: 'Deliver the original promise.', deadline: '2099-01-01T00:00:00Z' });
    await f.apply('commander', { operation: 'amend', thread, comment: request.id, body: 'Amended request' });
    const digest = (await f.state()).comments.find(c => c.id === request.id)!.amended!.digest;
    const answer = await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Answer to the amended request', in_reply_to: request.id });
    const answerId = answer.result.comment as string;
    await f.stop();
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    try {
      db.prepare("UPDATE workspace_requests SET request=json_set(request,'$.command.reply_digest',?) WHERE key=?").run(digest, answerId);
    } finally { db.close(); }
    await f.restart();
    expect((await f.thread(thread)).finished).toBe(false);
    expect((await f.thread(thread)).done).toBe(false);
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    let card = page.locator(`[data-recent="${thread}"]`);
    let row = card.locator(`[data-said="${request.id}"]`);
    await expect(row).toHaveAttribute('data-handled', 'false');
    await expect(row).toContainText('Edited');
    await expect(row).toContainText('Earlier text · Promise · open');
    await expect(row).toContainText('Deliver the original promise.');
    await expect(row).toContainText('Answered');
    await expect(row).toContainText('Answer to the amended request');
    await f.apply('fixture-codex', { operation: 'resolve_promise', thread, promise: promise.result.promise, evidence: null, reason: 'Superseded by the edit.' });
    expect((await f.thread(thread)).finished).toBe(true);
    expect((await f.thread(thread)).done).toBe(true);
    await page.reload();
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    await expect(page.locator(`details.finished [data-recent="${thread}"]`)).toHaveCount(1);
    await page.locator('details.finished summary').click();
    card = page.locator(`[data-recent="${thread}"]`);
    row = card.locator(`[data-said="${request.id}"]`);
    await expect(row).toHaveAttribute('data-handled', 'true');
    await expect(row).toContainText('Answered');
    await expect(row).toContainText('Earlier text · Promise · withdrawn');
    await expect(row).not.toContainText('Promise · open');
  } finally { await f.close(); }
});

test('generated outcome rule matches every kind and flag combination', () => {
  for (const kind of ['answered', 'declined', 'resolved', 'work', 'other', 'unknown']) {
    for (const current of [false, true]) {
      for (const present of [false, true]) {
        for (const taskFinished of [false, true]) {
          for (const reasoned of [false, true]) {
            const expected = ['answered', 'declined', 'resolved', 'work'].includes(kind)
              && current && present
              && (kind === 'answered' || (kind === 'work' ? taskFinished : reasoned));
            expect(outcomeHandled(kind, current, present, taskFinished, reasoned), `${kind} ${current} ${present} ${taskFinished} ${reasoned}`).toBe(expected);
          }
        }
      }
    }
  }
});

test('message handling ignores stale outcomes and accepts a matching current digest', () => {
  const data = {
    questions: [],
    journal: { tasks: [] },
    comments: [{ id: 'r', thread: 't', actor: 'fixture-codex', body: 'Reply' }],
    message_outcomes: [
      { thread: 't', source: 'm', kind: 'answered', reference: 'r', reason: null, digest: 'old' },
    ],
  } as unknown as Workspace;
  const comment = {
    sequence: 1, id: 'm', thread: 't', actor: 'commander', body: 'Edited text', recorded_at: '2026-01-01T00:00:00Z',
    source: { session: 'ac.workspace', event: 'm', snapshot: 'old' }, acknowledged_by: [], images: [], report: null,
    report_commit: null, amended: { id: 'a', at: '2026-01-01T00:01:00Z', digest: 'new', original: 'Original text' },
    mark: 'covered' as const,
  };
  const stale = messageHandling(data, comment);
  expect(stale.current).toEqual([]);
  expect(stale.earlier).toHaveLength(1);
  expect(stale.earlier[0].label).toBe('Earlier text · Answered');
  expect(stale.earlier[0].detail).toBe('Reply');
  expect(stale.handled).toBe(false);
  const current = messageHandling({ ...data, message_outcomes: [{ ...data.message_outcomes![0], digest: 'new' }] }, comment);
  expect(current.current).toHaveLength(1);
  expect(current.current[0].handled).toBe(true);
  expect(current.earlier).toEqual([]);
});

test('reviewing a follow-up while recognizing a decision leaves the separate request open', async ({ page }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Start', session: 'fixture-codex' });
    await f.enroll();
    const thread = (await f.apply('fixture-codex', { operation: 'discuss', target: { kind: 'main' }, body: 'Next milestone', session: 'fixture-codex' })).result.thread;
    const question = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which milestone?', options: ['Installation', 'Delivery'], respondent: 'commander', affects: [], supersedes: null });
    const say = async (body: string) => (await f.apply('commander', { operation: 'comment', thread, body })).result.comment;
    const choice = await say('Installation');
    const later = await say('Please send the documentation link too.');
    const digest = (await f.state()).comments.find(c => c.id === choice)!.source.snapshot;
    await f.apply('fixture-codex', { operation: 'recognize_answer', thread, question: question.key, basis: (await f.thread(thread)).basis, comment: choice, digest, choice: 'Installation', reviewed: [later], rationale: 'The link request leaves the choice unchanged.' });
    expect((await f.thread(thread)).finished).toBe(false);
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const card = page.locator(`[data-recent="${thread}"][data-kind="reply"]`);
    await expect(card.locator(`[data-said="${choice}"]`)).toContainText('Decision');
    await expect(card.locator(`[data-said="${later}"]`)).toContainText('No outcome yet');
    await f.apply('fixture-codex', { operation: 'comment', thread, in_reply_to: later, body: 'See the documentation.' });
    expect((await f.thread(thread)).done).toBe(true);
  } finally { await f.close(); }
});
