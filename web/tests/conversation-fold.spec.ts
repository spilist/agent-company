import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { outcomeHandled } from '../src/compose.generated.ts';
import { handlingForTreatment, messageHandling, shortActor, standingOf } from '../src/outcomes.ts';
import type { Thread, Workspace } from '../src/workspace.ts';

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
    await opened.locator(`[data-recent="${first}"] summary`).click();
    await opened.locator(`[data-recent="${first}"]`).getByRole('link', { name: 'Open in conversation' }).click();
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
    await expect.poll(async () => (await f.thread(task)).done).toBe(true);
    await expect(pane).toContainText('Agent post while the commander is watching.');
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
    await f.apply('fixture-codex', { operation: 'comment', thread: first, body: 'First answer' });
    const second = await f.apply('commander', { operation: 'comment', thread: first, body: 'Second ask' });
    const secondId = second.result.comment as string;
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    let card = page.locator(`[data-recent="${first}"]`);
    let firstRow = card.locator(`[data-said="${firstId}"]`);
    let secondRow = card.locator(`[data-said="${secondId}"]`);
    await expect(firstRow).toContainText('Reply');
    await expect(firstRow).toContainText('First answer');
    await expect(secondRow).toContainText('No outcome yet');
    await expect(secondRow).not.toContainText('First answer');
    await expect(firstRow).not.toContainText('Second ask');
    await f.apply('fixture-codex', { operation: 'comment', thread: first, body: 'Second answer' });
    await recent();
    const opened = page.getByRole('region', { name: 'Conversations started by you' });
    await expect(opened.locator(`[data-recent="${first}"]`)).toHaveCount(0);
    await page.locator('details.finished > summary').click();
    card = page.locator(`[data-recent="${first}"]`);
    await expect(card).toContainText('Second ask');
    await expect(card).toContainText('Second answer');
    await page.locator('details.finished > summary').click();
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
    await expect(card).toContainText('Acknowledged; answer follows');
    await expect(card).toContainText('Actual detailed answer');

    const workThread = await start('commander', 'Work ask');
    const workRequest = (await f.state()).comments.find(c => c.thread === workThread && c.body === 'Work ask')!;
    const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: workThread, basis: (await f.thread(workThread)).basis, mission: null, mission_revision: null, title: 'Recent work', intent: 'Show work state.', source: workRequest.source, reason: 'Interpret the ask.' })).result.object as string;
    const task = (await f.apply('fixture-codex', { operation: 'work', thread: workThread, basis: (await f.thread(workThread)).basis, mission: goal, mission_revision: 1, title: 'Running task', requirements: 'Show remaining work.', consumer: 'fixture-codex', session: 'fixture-codex', in_reply_to: workRequest.id })).result.object as string;
    const take = await f.apply('fixture-codex', { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected });
    await recent();
    card = page.locator(`[data-recent="${workThread}"]`);
    await expect(card).toContainText('Work · In progress');
    await expect(card).toContainText('Running task');
    const report = await f.apply('fixture-codex', { operation: 'report', task, expected: (await f.thread(task)).basis.task!.expected, sortie: take.result.key, summary: 'Ready.', evidence: [{ reference: 'fixture', observation: 'Delivered.' }] });
    await f.apply('fixture-codex', { operation: 'assess', task, expected: (await f.thread(task)).basis.task!.expected, report: report.result.key, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'fixture', observation: 'Counterexample: Running work hidden.\nRuled out by reading the task phase.' }] });
    await recent();
    await expect(opened.locator(`[data-recent="${workThread}"]`)).toHaveCount(0);
    await page.locator('details.finished > summary').click();
    card = page.locator(`[data-recent="${workThread}"]`);
    await expect(card).toContainText('Work · Complete');
    await page.locator('details.finished > summary').click();

    const openedTask = (await f.apply('commander', { operation: 'open', title: 'Opened task', body: 'Opening request', requirements: 'Complete it.', session: 'fixture-codex', consumer: 'fixture-codex' })).result.object as string;
    const openTake = await f.apply('fixture-codex', { operation: 'take', task: openedTask, expected: (await f.thread(openedTask)).basis.task!.expected });
    const openReport = await f.apply('fixture-codex', { operation: 'report', task: openedTask, expected: (await f.thread(openedTask)).basis.task!.expected, sortie: openTake.result.key, summary: 'Ready.', evidence: [{ reference: 'fixture', observation: 'Delivered.' }] });
    await f.apply('fixture-codex', { operation: 'assess', task: openedTask, expected: (await f.thread(openedTask)).basis.task!.expected, report: openReport.result.key, verdict: 'accept', summary: 'Accepted.', evidence: [{ reference: 'fixture', observation: 'Counterexample: Opening shows no outcome.\nRuled out by reading the task phase.' }] });
    await recent();
    await page.locator('details.finished > summary').click();
    card = page.locator(`[data-recent="${openedTask}"]`);
    await expect(card).toContainText('Work · Complete');
    await expect(card).not.toContainText('No outcome yet');
    const legacyThread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'task', id: openedTask }, body: 'Legacy opening request', session: 'fixture-codex' })).result.thread as string;
    expect(legacyThread).not.toBe(openedTask);
    await recent();
    await page.locator('details.finished > summary').click();
    card = page.locator(`[data-recent="${legacyThread}"]`);
    await expect(card).toContainText('Work · Complete');
    await expect(card).not.toContainText('No outcome yet');
    await page.locator('details.finished > summary').click();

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
    await page.locator('details.finished > summary').click();
    card = page.locator(`[data-recent="${decisionThread}"]`);
    await expect(card).toContainText('Decision');
    await expect(card).not.toContainText('No outcome yet');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    await page.screenshot({ path: info.outputPath('recent-390.png') });
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.screenshot({ path: info.outputPath('recent-1280.png') });
  } finally { await f.close(); }
});

test('Recent renders optional terminal statements through the shared handling rows at phone width', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    const opened = await f.apply('commander', { operation: 'open', title: 'Terminal goal', body: 'Terminal request', requirements: 'Read terminal rows.', session: 'fixture-codex', consumer: 'fixture-codex' });
    void opened;
    await f.enroll();
    const goal = (await f.state()).goals[0].mission;
    const statements = [
      { session: 'main-codex', event: 'term-none', recorded_at: '2026-12-20T01:00:00Z', text: 'A terminal remark with no treatment', treatment: null },
      { session: 'main-codex', event: 'term-work', recorded_at: '2026-12-20T01:01:00Z', text: 'A terminal remark that opened a goal', treatment: { kind: 'work', reference: goal, title: 'Terminal goal from terminal' } },
      { session: 'main-codex', event: 'term-commissioned', recorded_at: '2026-12-20T01:02:00Z', text: 'A terminal remark commissioning main', treatment: { kind: 'commissioned', reference: 'commission', title: null } },
    ];
    await page.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'stats') return route.continue();
      const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
      const data = await response.json();
      await route.fulfill({ response, json: { ...data, terminal: { statements, read_through: statements.at(-1)!.recorded_at, captured_later: 0, unread: [] } } });
    });
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const terminal = page.getByRole('region', { name: 'Said in the terminal' });
    await expect(terminal.locator('[data-recent-terminal="term-none"]')).toContainText('No outcome yet');
    await expect(terminal.locator('[data-recent-terminal="term-work"]')).toContainText('Work · In progress');
    await expect(terminal.locator('[data-recent-terminal="term-work"]')).toContainText('Terminal goal from terminal');
    await expect(terminal.locator('[data-recent-terminal="term-commissioned"]')).toContainText('Commissioned');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    await page.screenshot({ path: info.outputPath('recent-terminal-390.png') });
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

test('terminal treatment rows use the shared handling labels and states', () => {
  const data = {
    goals: [
      { mission: 'open-goal', closed: false },
      { mission: 'done-goal', closed: true },
    ],
  } as unknown as Workspace;
  expect(handlingForTreatment(data, null)).toMatchObject({ label: 'No outcome yet', handled: false, tone: 'open' });
  expect(handlingForTreatment(data, { kind: 'work', reference: 'open-goal', title: 'Open goal' })).toMatchObject({ label: 'Work · In progress', detail: 'Open goal', handled: false, tone: 'work' });
  expect(handlingForTreatment(data, { kind: 'work', reference: 'done-goal', title: 'Done goal' })).toMatchObject({ label: 'Work · Complete', detail: 'Done goal', handled: true, tone: 'work-done' });
  expect(handlingForTreatment(data, { kind: 'work', reference: 'missing', title: 'Missing goal' })).toMatchObject({ label: 'Work · Unknown', handled: false });
  expect(handlingForTreatment(data, { kind: 'commissioned', reference: 'main-commission', title: null })).toMatchObject({ label: 'Commissioned', handled: true });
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

// Pseudonymous examples only: no operating text, capture or session identifier appears here.
const recentAsks = [
  'Report files need the date in their names so I can find them by month.',
  'Move the schedule mail to Monday at ten.',
  'Fix the first column of the mobile table.',
  'Show names on the map.',
  'Sort last month by amount.',
  'Make the default alert quiet.',
  'Group the card statement by amount.',
  'Rename the cover image of the guide.',
];

async function seedRecent(f: Fixture) {
  const start = async (body: string) => (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
  const ids: string[] = [];
  for (const body of recentAsks) ids.push(await start(body));
  await f.enroll();
  const [answered, , decided, working] = ids;
  await f.apply('fixture-codex', { operation: 'comment', thread: answered, body: 'Which name should the monthly file use?' });
  await f.apply('fixture-codex', { operation: 'comment', thread: decided, body: 'Sliding sideways keeps the first column visible.' });
  await f.apply('fixture-codex', { operation: 'question', thread: decided, basis: (await f.thread(decided)).basis, body: 'Keep the first column fixed?', options: ['Yes', 'No'], respondent: 'commander', affects: [], supersedes: null });
  const request = (await f.state()).comments.find(c => c.thread === working && c.body === recentAsks[3])!;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: working, basis: (await f.thread(working)).basis, mission: null, mission_revision: null, title: 'Map names', intent: 'Show names.', source: request.source, reason: 'Interpret the ask.' })).result.object as string;
  await f.apply('fixture-codex', { operation: 'work', thread: working, basis: (await f.thread(working)).basis, mission: goal, mission_revision: 1, title: 'Show place names', requirements: 'Names are readable.', consumer: 'fixture-codex', session: 'fixture-codex', in_reply_to: request.id });
  return { ids, answered, decided, working };
}

test('Recent compares eight conversations on a phone with one standing per row', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    const { decided, working } = await seedRecent(f);
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const rows = page.locator('[data-recent]');
    await expect(rows.first()).toBeVisible();
    // The 2296385d capture used about 210px a row; the opening screen must now compare at least six.
    const boxes = await rows.evaluateAll(els => els.map(e => { const r = e.getBoundingClientRect(); return { top: r.top, bottom: r.bottom, height: r.height }; }));
    expect(boxes.length).toBeGreaterThanOrEqual(6);
    expect(boxes.filter(b => b.bottom <= 844).length).toBeGreaterThanOrEqual(6);
    for (const box of boxes) expect(box.height).toBeLessThan(110);
    await page.screenshot({ path: info.outputPath('recent-390.png') });
    // A decision comes first, then waiting asks, then running work; a registered task is not resolved.
    const order = await rows.evaluateAll(els => els.map(e => e.getAttribute('data-standing')));
    expect(order[0]).toBe('decision');
    expect(order.indexOf('waiting')).toBeLessThan(order.indexOf('work'));
    await expect(page.locator(`[data-recent="${working}"] summary .chip`)).toHaveText('Work in progress');
    await expect(page.locator(`[data-recent="${decided}"] summary .chip`)).toHaveText('Needs your decision');
    // The title and the original are never both printed in one collapsed row.
    // Each ask is printed exactly once in its collapsed row, never as title and again as original.
    const texts = await rows.locator('summary').allInnerTexts();
    for (const ask of recentAsks.filter(a => a !== recentAsks[0])) expect(texts.filter(t => t.includes(ask)).length, ask).toBe(1);
    for (const text of texts) for (const ask of recentAsks) expect(text.split(ask).length - 1, text).toBeLessThanOrEqual(1);
    // The pending question is readable without opening the conversation.
    await expect(page.locator(`[data-recent="${decided}"] summary .lead`)).toContainText('Keep the first column fixed?');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  } finally { await f.stop(); }
});

test('Recent reads a statement in place without opening the conversation or losing position', async ({ page }) => {
  const f = new Fixture();
  try {
    page.setDefaultTimeout(4000);
    await page.setViewportSize({ width: 390, height: 520 });
    await f.start();
    const { ids } = await seedRecent(f);
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const marks: string[] = [];
    page.on('request', r => { if (r.url().includes('/api/conversation-fold')) marks.push(r.url()); });
    const search = page.getByLabel('Find a conversation');
    await search.fill('');
    const target = page.locator(`[data-recent="${ids[5]}"]`);
    await target.scrollIntoViewIfNeeded();
    const before = await target.evaluate(e => Math.round(e.getBoundingClientRect().top));
    await target.locator('summary').click();
    await expect(target.getByText('Open in conversation')).toBeVisible();
    await expect(target).toContainText(recentAsks[5]);
    expect(Math.abs((await target.evaluate(e => Math.round(e.getBoundingClientRect().top))) - before)).toBeLessThanOrEqual(1);
    await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toHaveCount(0);
    expect(marks).toEqual([]);
    await target.locator('summary').click();
    await expect(target.getByText('Open in conversation')).toBeHidden();
    // Only the explicit link enters the conversation.
    const answeredRow = page.locator(`[data-recent="${ids[1]}"]`);
    await answeredRow.locator('summary').click();
    await answeredRow.getByText('Open in conversation').click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toBeVisible();
  } finally { await f.stop(); }
});

test('Recent keeps the same reading on a wide screen', async ({ page }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 1280, height: 800 });
    await f.start();
    await seedRecent(f);
    await f.connect(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const rows = page.locator('[data-recent]');
    await expect(rows.first()).toBeVisible();
    for (const h of await rows.evaluateAll(els => els.map(e => e.getBoundingClientRect().height))) expect(h).toBeLessThan(110);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(1280);
    // A draft in the docked conversation and its position survive reading another row in place.
    await rows.nth(1).locator('summary').click();
    await rows.nth(1).getByRole('link', { name: 'Open in conversation' }).click();
    const field = page.getByRole('textbox', { name: 'Message', exact: true });
    await field.fill('Unfinished reply');
    const url = page.url();
    await rows.nth(2).locator('summary').click();
    await expect(rows.nth(2)).toContainText('Open in conversation');
    await expect(field).toHaveValue('Unfinished reply');
    expect(page.url()).toBe(url);
  } finally { await f.stop(); }
});

test('a long session identifier never reaches a row and an unreadable source is not handled', () => {
  expect(shortActor('main-codex-01a28e37-3575-7293-9453-baff9444ba16')).toBe('main-codex');
  expect(shortActor('You')).toBe('You');
  const comment = { id: 'c1', thread: 't1', actor: 'commander', body: 'Ask', sequence: 1 };
  const data = {
    questions: [], threads: [], journal: { tasks: [] }, comments: [comment],
    message_outcomes: [{ source: 'c1', kind: 'answered', reference: 'missing-reply', digest: null }],
  } as unknown as Workspace;
  const handling = messageHandling(data, comment as never);
  expect(handling.handled).toBe(false);
  expect(handling.current[0].label).toBe('Answered · source unreadable');
});

const quietThread = (over: Partial<Thread['status']> = {}) => ({ id: 't1', status: { state: 'open', label: 'Conversation', needs_me: false, also_needs_me: false, ...over } }) as unknown as Thread;
const sayAs = (id: string) => ({ id, thread: 't1', actor: 'commander', body: `Ask ${id}`, sequence: 1 });
const baseData = (extra: object = {}) => ({ questions: [], threads: [], journal: { tasks: [] }, comments: [], message_outcomes: [], ...extra }) as unknown as Workspace;

test('a standing never reads a registered task, an old answer or a missing source as handled', () => {
  const ask = sayAs('c1');
  // Nothing recorded: waiting.
  expect(standingOf(baseData({ comments: [ask] }), quietThread(), [ask as never]).label).toBe('Awaiting reply');
  // A work outcome whose task is gone is not running work.
  const lost = baseData({ comments: [ask], message_outcomes: [{ source: 'c1', kind: 'work', reference: 'gone', digest: null }] });
  expect(standingOf(lost, quietThread(), [ask as never]).standing).toBe('waiting');
  // A registered, unfinished task is work in progress, never handled.
  const task = { id: 'k1', state: { phase: 'running' }, revisions: [{ title: 'Build it' }], reference: null };
  const running = baseData({ comments: [ask], journal: { tasks: [task] }, message_outcomes: [{ source: 'c1', kind: 'work', reference: 'k1', digest: null }] });
  expect(standingOf(running, quietThread(), [ask as never])).toMatchObject({ standing: 'work', label: 'Work in progress' });
  // An answer to an earlier text does not settle the amended text.
  const amended = { ...ask, amended: { digest: 'new' } };
  const earlier = baseData({ comments: [{ id: 'r1', thread: 't1', actor: 'fixture-codex', body: 'Old answer', sequence: 2 }, amended], message_outcomes: [{ source: 'c1', kind: 'answered', reference: 'r1', digest: 'old' }] });
  expect(standingOf(earlier, quietThread(), [amended as never]).standing).toBe('waiting');
  // An answer whose source cannot be read says so.
  const gone = baseData({ comments: [ask], message_outcomes: [{ source: 'c1', kind: 'answered', reference: 'missing', digest: null }] });
  expect(standingOf(gone, quietThread(), [ask as never])).toMatchObject({ standing: 'unreadable', label: 'Source unreadable' });
  // A pending decision outranks everything and names its question.
  const pending = baseData({ comments: [ask], questions: [{ id: 'q1', thread: 't1', respondent: 'commander', current: true, answer: null, state: 'yours', body: 'Which road?' }] });
  expect(standingOf(pending, quietThread({ needs_me: true }), [ask as never])).toMatchObject({ standing: 'decision', lead: 'Which road?' });
});
