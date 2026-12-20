import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { messageHandling, shortActor, standingOf } from '../src/outcomes.ts';
import type { Thread, Workspace } from '../src/workspace.ts';

// Pseudonymous examples only: no operating text, capture or session identifier appears here.
const asks = [
  'Report files need the date in their names so I can find them by month.',
  'Move the schedule mail to Monday at ten.',
  'Fix the first column of the mobile table.',
  'Show names on the map.',
  'Sort last month by amount.',
  'Make the default alert quiet.',
  'Group the card statement by amount.',
  'Rename the cover image of the guide.',
];

async function seed(f: Fixture) {
  const start = async (body: string) => (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
  const ids: string[] = [];
  for (const body of asks) ids.push(await start(body));
  await f.enroll();
  const [answered, , decided, working] = ids;
  await f.apply('fixture-codex', { operation: 'comment', thread: answered, body: 'Which name should the monthly file use?' });
  await f.apply('fixture-codex', { operation: 'comment', thread: decided, body: 'Sliding sideways keeps the first column visible.' });
  await f.apply('fixture-codex', { operation: 'question', thread: decided, basis: (await f.thread(decided)).basis, body: 'Keep the first column fixed?', options: ['Yes', 'No'], respondent: 'commander', affects: [], supersedes: null });
  const request = (await f.state()).comments.find(c => c.thread === working && c.body === asks[3])!;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread: working, basis: (await f.thread(working)).basis, mission: null, mission_revision: null, title: 'Map names', intent: 'Show names.', source: request.source, reason: 'Interpret the ask.' })).result.object as string;
  await f.apply('fixture-codex', { operation: 'work', thread: working, basis: (await f.thread(working)).basis, mission: goal, mission_revision: 1, title: 'Show place names', requirements: 'Names are readable.', consumer: 'fixture-codex', session: 'fixture-codex', in_reply_to: request.id });
  return { ids, answered, decided, working };
}

test('Recent compares eight conversations on a phone with one standing per row', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    const { decided, working } = await seed(f);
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
    for (const ask of asks.filter(a => a !== asks[0])) expect(texts.filter(t => t.includes(ask)).length, ask).toBe(1);
    for (const text of texts) for (const ask of asks) expect(text.split(ask).length - 1, text).toBeLessThanOrEqual(1);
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
    const { ids } = await seed(f);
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
    await expect(target).toContainText(asks[5]);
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
    await seed(f);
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

const quiet = (over: Partial<Thread['status']> = {}) => ({ id: 't1', status: { state: 'open', label: 'Conversation', needs_me: false, also_needs_me: false, ...over } }) as unknown as Thread;
const say = (id: string) => ({ id, thread: 't1', actor: 'commander', body: `Ask ${id}`, sequence: 1 });
const base = (extra: object = {}) => ({ questions: [], threads: [], journal: { tasks: [] }, comments: [], message_outcomes: [], ...extra }) as unknown as Workspace;

test('a standing never reads a registered task, an old answer or a missing source as handled', () => {
  const ask = say('c1');
  // Nothing recorded: waiting.
  expect(standingOf(base({ comments: [ask] }), quiet(), [ask as never]).label).toBe('Awaiting reply');
  // A work outcome whose task is gone is not running work.
  const lost = base({ comments: [ask], message_outcomes: [{ source: 'c1', kind: 'work', reference: 'gone', digest: null }] });
  expect(standingOf(lost, quiet(), [ask as never]).standing).toBe('waiting');
  // A registered, unfinished task is work in progress, never handled.
  const task = { id: 'k1', state: { phase: 'running' }, revisions: [{ title: 'Build it' }], reference: null };
  const running = base({ comments: [ask], journal: { tasks: [task] }, message_outcomes: [{ source: 'c1', kind: 'work', reference: 'k1', digest: null }] });
  expect(standingOf(running, quiet(), [ask as never])).toMatchObject({ standing: 'work', label: 'Work in progress' });
  // An answer to an earlier text does not settle the amended text.
  const amended = { ...ask, amended: { digest: 'new' } };
  const earlier = base({ comments: [{ id: 'r1', thread: 't1', actor: 'fixture-codex', body: 'Old answer', sequence: 2 }, amended], message_outcomes: [{ source: 'c1', kind: 'answered', reference: 'r1', digest: 'old' }] });
  expect(standingOf(earlier, quiet(), [amended as never]).standing).toBe('waiting');
  // An answer whose source cannot be read says so.
  const gone = base({ comments: [ask], message_outcomes: [{ source: 'c1', kind: 'answered', reference: 'missing', digest: null }] });
  expect(standingOf(gone, quiet(), [ask as never])).toMatchObject({ standing: 'unreadable', label: 'Source unreadable' });
  // A pending decision outranks everything and names its question.
  const pending = base({ comments: [ask], questions: [{ id: 'q1', thread: 't1', respondent: 'commander', current: true, answer: null, state: 'yours', body: 'Which road?' }] });
  expect(standingOf(pending, quiet({ needs_me: true }), [ask as never])).toMatchObject({ standing: 'decision', lead: 'Which road?' });
});
