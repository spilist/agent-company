import { test, expect } from '@playwright/test';
import { resolve } from 'node:path';
import { attention, isFrameCurrent, sameBasis, type Frame, type Target, type Thread, type Workspace } from '../src/workspace.ts';

const before = '2026-12-06T02:43:06.856Z';
const framed = '2026-12-06T02:43:37.576Z';
const assessed = '2026-12-06T02:43:59.197Z';
const refreshed = '2026-12-06T02:44:00.000Z';

function observation(target: Target = { kind: 'main' }) {
  const basis = { context_revision: 1, coverage: { count: 1, digest: 'unchanged-source', last_message: 'request' }, previous: null, task: null, mission_revision: null };
  const thread: Thread = { id: 'conversation', target, revision: 1, generation: 1, session: 'owner', route_role: 'main', coverage: basis.coverage, basis };
  const frame: Frame = { id: 'frame', thread: thread.id, actor: 'owner', basis: structuredClone(basis), title: 'Assess the result', summary: 'Technical assessment is pending.', next: 'The consumer assesses the report.', attention: 'main', links: [{ kind: 'task', id: 'work' }], evidence: [], recorded_at: framed };
  const entry = (object: string, recorded_at: string) => ({ sequence: 1, request: { key: 'record', actor: 'consumer', command: {} }, receipt: { object, recorded_at } });
  const data: Workspace = { schema: 'ac.workspace.v3', actor: 'owner', sessions: [], grants: [], commissions: [], questions: [], interpretations: [], frames: [frame], threads: [thread], comments: [], wiki: { proposals: [], publications: [] }, delivery: { attempts: [], connectors: [], pending: [] }, journal: {
    schema: 'ac.journal.v1', store: 'test-only', observed_at: assessed, missions: [{ id: 'goal', revisions: [] }],
    tasks: [{ id: 'work', mission: 'goal', state: { phase: 'reported', revision: 2, generation: 2 }, current_sortie: 'sortie', latest_report: 'report', reference: null, revisions: [], sorties: [], reports: [], assessments: [] }],
    entries: [entry('work', before)],
  } };
  return { data, thread, frame, entry };
}

test('a linked technical assessment invalidates the earlier interpretation without a new message', () => {
  const { data, thread, frame, entry } = observation();
  expect(isFrameCurrent(data, thread, frame)).toBe(true);
  data.journal.tasks[0].state.phase = 'accepted';
  data.journal.entries.push(entry('work', assessed));
  expect(sameBasis(frame.basis, thread.basis)).toBe(true);
  expect(isFrameCurrent(data, thread, frame)).toBe(false);
  expect(attention(data, thread)).toBe('New input to consider');
  expect(frame.summary).toBe('Technical assessment is pending.');
  expect(isFrameCurrent(data, thread, { ...frame, recorded_at: refreshed, summary: 'Technical assessment accepted; human acceptance is separate.' })).toBe(true);
});

test('interpreted work and direct task conversations have the same freshness boundary', () => {
  for (const direct of [false, true]) {
    const { data, thread, frame, entry } = observation(direct ? { kind: 'task', id: 'work' } : { kind: 'main' });
    frame.links = [];
    if (!direct) data.interpretations.push({ id: 'interpretation', kind: 'work', thread: thread.id, object: 'work', actor: 'owner', basis: thread.basis, recorded_at: before });
    data.journal.entries.push(entry('work', assessed));
    expect(isFrameCurrent(data, thread, frame)).toBe(false);
  }
});

test('mission links include their work and task links include their mission revisions', () => {
  for (const object of ['work', 'goal']) {
    const { data, thread, frame, entry } = observation();
    if (object === 'work') frame.links = [{ kind: 'mission', id: 'goal' }];
    data.journal.entries.push(entry(object, assessed));
    expect(isFrameCurrent(data, thread, frame)).toBe(false);
  }
});

test('an unrelated task or a sibling conversation does not invalidate a frame', () => {
  const { data, thread, frame, entry } = observation();
  data.journal.entries.push(entry('unrelated-work', assessed));
  data.interpretations.push({ id: 'sibling-link', kind: 'work', thread: 'sibling', object: 'unrelated-work', actor: 'owner', basis: thread.basis, recorded_at: before });
  expect(isFrameCurrent(data, thread, frame)).toBe(true);
});

test('journal changes without a new report still invalidate the frame', () => {
  const { data, thread, frame, entry } = observation();
  data.journal.tasks[0].state.phase = 'cancelled';
  data.journal.entries.push(entry('work', assessed));
  expect(data.journal.tasks[0].reports).toEqual([]);
  expect(isFrameCurrent(data, thread, frame)).toBe(false);
});

test('equal or unreadable evidence times cannot establish currentness', () => {
  for (const at of [framed, 'unknown']) {
    const { data, thread, frame, entry } = observation();
    data.journal.entries.push(entry('work', at));
    expect(isFrameCurrent(data, thread, frame)).toBe(false);
  }
  const { data, thread, frame } = observation();
  expect(isFrameCurrent(data, thread, { ...frame, recorded_at: 'unknown' })).toBe(false);
});

test('new conversation input remains stale even after a later frame timestamp', () => {
  const { data, thread, frame } = observation();
  thread.basis.coverage = { count: 2, digest: 'new-input', last_message: 'correction' };
  expect(isFrameCurrent(data, thread, { ...frame, recorded_at: refreshed })).toBe(false);
});

test('the board and conversation stop calling an assessed interpretation current, including after reload', async ({ page }) => {
  const { data, thread, frame, entry } = observation();
  const task = data.journal.tasks[0];
  task.revisions.push({ revision: 2, mission_revision: 1, title: 'Inspect the installed caller', requirements: 'Retain the observed result.', consumer: 'consumer', authority: 'Test data only', reason: 'Reproduce linked assessment currency', actor: 'owner', recorded_at: before });
  task.reports.push({ id: 'report', sortie: 'sortie', basis: { mission_revision: 1, revision: 2, generation: 2 }, actor: 'owner', outcome: 'delivered', summary: 'Observed the installed caller.', resume_when: null, evidence: [], recorded_at: before });
  data.interpretations.push({ id: 'work-link', kind: 'work', thread: thread.id, object: task.id, actor: 'owner', basis: thread.basis, recorded_at: before });
  const commands: string[] = [];
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    if (path === 'api/state') await route.fulfill({ json: data });
    else if (path === 'api/identity') await route.fulfill({ status: 404 });
    else if (path.startsWith('api/')) { commands.push(path); await route.fulfill({ status: 405 }); }
    else await route.fulfill({ path: resolve('dist/workspace', path || 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('read-only-browser-test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const card = page.locator(`article[data-thread="${thread.id}"]`);
  const pane = page.getByRole('complementary', { name: 'Selected conversation' });
  await card.locator('.note-content').click();
  await expect(pane.getByText('CURRENT INTERPRETATION', { exact: true })).toBeVisible();

  task.state.phase = 'accepted';
  task.assessments.push({ id: 'assessment', report: 'report', basis: { mission_revision: 1, revision: 2, generation: 2 }, consumer: 'consumer', verdict: 'accept', summary: 'Accepted technical result.', evidence: [], recorded_at: assessed });
  data.journal.entries.push(entry(task.id, assessed));
  await expect(pane.getByText('EARLIER INTERPRETATION · NEW CONTEXT', { exact: true })).toBeVisible();
  await expect(pane.getByText('CURRENT INTERPRETATION', { exact: true })).toHaveCount(0);
  await expect(card.locator('.next')).toContainText('EARLIER INTERPRETATION');
  await page.reload();
  await card.locator('.note-content').click();
  await expect(pane.getByText('EARLIER INTERPRETATION · NEW CONTEXT', { exact: true })).toBeVisible();
  await pane.getByRole('button', { name: 'Work & evidence', exact: true }).click();
  await expect(pane.getByText('Complete', { exact: true })).toBeVisible();
  await expect(pane.getByText('accept · Accepted technical result.', { exact: true })).toBeVisible();

  data.frames.push({ ...frame, id: 'refreshed', recorded_at: refreshed, summary: 'Technical assessment accepted; human acceptance is separate.', next: 'Wait for a new eligible case.' });
  await pane.getByRole('button', { name: 'Conversation', exact: true }).click();
  await expect(pane.getByText('CURRENT INTERPRETATION', { exact: true })).toBeVisible();
  await expect(pane.getByText('Technical assessment accepted; human acceptance is separate.', { exact: true })).toBeVisible();
  expect(commands).toEqual([]);
});
