import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { createInterface } from 'node:readline';
import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { test, expect, type Locator } from '@playwright/test';
import { Fixture, pauseClock, wake } from './workspace-fixture.ts';
const binary = resolve('../target/debug/ac');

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

const parts = (row: Locator) => row.locator('.about, .said, .answer, .now').allTextContents().then(all => all.map(text => text.replace(/\s+/g, ' ').trim()));

test('Recent gives each thing I said its own answer and what happens now, marks an answer until it was on a screen, and reads no board for it', async ({ page, browser }) => {
  test.setTimeout(60000);
  const f = new Fixture(), context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start(); await f.connect(page);
    const { original } = await finishedTask(f, page, 'Make it and tell me.');
    await page.close();
    await f.apply('fixture-codex', { operation: 'comment', thread: original, body: 'It is made.' });
    const start = async (actor: string, body: string) => (await f.apply(actor, { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
    const comment = (actor: string, thread: string, body: string, more = {}) => f.apply(actor, { operation: 'comment', thread, body, ...more });
    const thread = await start('commander', 'First message'), first = (await f.said(thread)).id;
    const also = (await comment('commander', thread, 'Also fix the other')).key as string;
    const reply = `“First message”: **Ready** today.\n\n${'A line of the answer.\n\n'.repeat(80)}Its end.`;
    const { key: answeredBy } = await comment('fixture-codex', thread, reply);
    await f.apply('fixture-codex', { operation: 'message_outcome', thread, source: first, kind: 'answered', reference: answeredBy });
    const second = await start('commander', 'Second message'), topic = await start('fixture-codex', 'Agent started a topic');
    await comment('commander', topic, '- 100 USD (fee)');
    const phone = await context.newPage(), boards: string[] = [];
    phone.on('request', r => { if (r.headers()['ac-view'] === 'board') boards.push(r.headers()['ac-scope'] ?? 'whole'); });
    await f.openAuthenticated(phone, '/agent-company/');
    const recent = phone.getByRole('region', { name: 'Recent conversations' }), said = (id: string) => recent.locator(`[data-said="${id}"]`), of = (id: string) => recent.locator(`[data-recent="${id}"]`);
    const tab = phone.getByRole('button', { name: 'Recent', exact: true });
    await tab.tap();
    await expect.poll(() => recent.locator('[data-recent]').evaluateAll(all => all.map(one => one.getAttribute('data-recent')))).toEqual([topic, second, thread, thread, original]);
    expect(await parts(of(topic))).toEqual(['Agent started a topic', '- 100 USD (fee)', 'No answer yet · Reply due from main']);
    expect(await parts(of(second))).toEqual(['Second message', 'No answer yet · Reply due from main']);
    expect(await parts(said(also)), 'not the answer to the other message').toEqual(['First message', 'Also fix the other', 'No answer yet']);
    const ready = expect.stringMatching(/^● “First message”: Ready today\. (A line of the answer\. )+A?[a-z ]*…$/);
    expect(await parts(said(first))).toEqual(['First message', ready]);
    await comment('fixture-codex', thread, 'The other is fixed too.');
    await expect.poll(() => parts(said(also)), { timeout: 15000 }).toEqual(['First message', 'Also fix the other', '● The other is fixed too.']);
    await expect(of(original), 'an accepted row folds only after its answer was seen').toBeVisible();
    expect(boards).toEqual([]);

    await said(first).tap();
    const pane = phone.getByRole('complementary', { name: 'Selected conversation' }), answer = pane.getByRole('article', { name: 'Message from main', exact: true }).first(), box = pane.locator('.pane-body');
    await expect(answer).toContainText('Its end.'); await expect(pane.getByRole('article', { name: 'Message from You', exact: true }).getByText('Answered', { exact: true })).toHaveCount(1);
    const offset = () => answer.evaluate(el => Math.round(el.getBoundingClientRect().top - el.closest('.pane-body')!.getBoundingClientRect().top));
    await expect.poll(offset, 'the answer starts at the top').toBeLessThan(12); expect(await offset()).toBeGreaterThan(-12);
    const unseen = async () => [(await f.said(thread, 'First message')).answer!.unseen, (await f.said(thread, 'Also fix the other')).answer!.unseen];
    await expect.poll(unseen, 'the answer below the screen stays new on every device').toEqual([false, true]);
    const words = pane.getByText('The other is fixed too.'), under = () => words.evaluate(el => el.getBoundingClientRect().top - el.closest('.pane-body')!.getBoundingClientRect().bottom);
    await box.evaluate((el, by) => { el.scrollTop += by; }, await under() + 10);
    expect(Math.abs(await under() + 10)).toBeLessThan(2);
    await phone.waitForTimeout(500);
    expect(await unseen(), 'its name alone is on the screen').toEqual([false, true]);
    const hide = (hidden: boolean) => phone.evaluate(hidden => { Object.defineProperty(document, 'hidden', { configurable: true, value: hidden }); document.dispatchEvent(new Event('visibilitychange')); }, hidden);
    await hide(true);
    await box.evaluate(el => { el.scrollTop = el.scrollHeight; });
    await phone.waitForTimeout(500);
    expect(await unseen(), 'nobody looks at a page in the background').toEqual([false, true]);
    await hide(false);
    await expect.poll(unseen).toEqual([false, false]);
    await tab.tap();
    await expect(recent.getByRole('img', { name: 'New answer' })).toHaveCount(1);
    await comment('fixture-codex', thread, 'One more thing.', { in_reply_to: also });
    await expect.poll(() => parts(said(also)), { timeout: 15000 }).toEqual(['First message', 'Also fix the other', '● One more thing.']);
    expect((await parts(said(first)))[1]).toMatch(/^“First message”: Ready today\. A line/);
    await of(original).tap();
    await expect.poll(async () => (await f.said(original)).answer!.unseen).toBe(false);
    await tab.tap();
    await recent.getByText('1 accepted', { exact: true }).tap();
    expect((await parts(of(original)))[0]).toBe('Make it and tell me.');
    expect(boards).not.toContain('whole');
    await phone.getByLabel('Find a conversation').fill('One more thing');
    await expect(phone.getByLabel('Matching conversations').getByRole('link')).toContainText('One more thing.');
  } finally { await context.close(); await f.close(); }
});

test('a reply on a report above a long conversation opens from its row, and each promise stands at the message it answers', async ({ page, browser }) => {
  const f = new Fixture(), context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start(); await f.connect(page);
    const { original, goal, task } = await finishedTask(f, page, 'Make it.');
    await page.close();
    const comment = async (actor: string, body: string, more = {}) => (await f.apply(actor, { operation: 'comment', thread: task, body, ...more })).key as string;
    const asked = await comment('commander', 'Is the report right?');
    for (const body of ['I will read it.', 'I will read it twice.']) await f.apply('fixture-codex', { operation: 'promise', thread: task, source: asked, body, deadline: '2099-12-20T00:00:00Z' });
    const reply = await comment('fixture-codex', 'It is right at this commit.', { in_reply_to: asked, report: (await f.state()).journal.tasks.find(t => t.id === task)!.latest_report! });
    for (let n = 0; n < 12; n++) await comment('fixture-claude', `Note ${n} ${'word '.repeat(300)}`);
    await comment('commander', 'And the next one?');
    const { key: more } = await f.apply('commander', { operation: 'comment', thread: original, body: 'Make another.' });
    const { result: { object: dropped } } = await f.apply('fixture-codex', { operation: 'work', thread: original, basis: (await f.thread(original)).basis, mission: goal, mission_revision: 1, title: 'Another', requirements: 'Another.', consumer: 'commander', session: 'fixture-codex' });
    await f.apply('fixture-codex', { operation: 'message_outcome', thread: original, source: more, kind: 'work', reference: dropped });
    await f.apply('commander', { operation: 'cancel', task: dropped, expected: (await f.thread(dropped)).basis.task!.expected, reason: 'Not needed.' });
    const lost = (await f.apply('fixture-codex', { operation: 'work', thread: original, basis: (await f.thread(original)).basis, mission: goal, mission_revision: 1, title: 'Lost', requirements: 'Lost.', consumer: 'commander', session: 'fixture-codex' })).result.object as string;
    const phone = await context.newPage();
    await phone.route('**/api/state', async route => { const response = await route.fetch(); if (response.status() !== 200) return route.fulfill({ response }); const view = await response.json(); view.home?.blocked.push({ mission: goal, goal_title: '', task: lost, title: 'Lost', thread: null, state: 'unknown', reason: '', since: null }); await route.fulfill({ response, json: view }); });
    await f.openAuthenticated(phone, '/agent-company/');
    await phone.getByRole('button', { name: 'Recent', exact: true }).tap();
    const rows = phone.locator(`[data-recent="${task}"]`);
    expect(await parts(rows.first())).toEqual(['Finish the thread', 'And the next one?', 'No answer yet · Reply due from main']);
    expect((await parts(phone.locator(`[data-recent="${original}"]`).first())).at(-1)).toBe('No answer yet · Reply due from main · 1 unknown, 1 cancelled');
    expect((await parts(rows.last())).slice(-2)).toEqual(['● It is right at this commit.', expect.stringMatching(/^Promised by Dec 20, [^·]+ · Promised by Dec 20, [^·]+$/)]);
    await rows.last().tap();
    await phone.unrouteAll({ behavior: 'ignoreErrors' });
    await expect(phone.locator(`[data-entry="message:${reply}"]`)).toBeInViewport();
    await expect.poll(async () => (await f.said(task, 'Is the report right?')).answer!.unseen).toBe(false);
  } finally { await context.close(); await f.close(); }
});

test('Recent of a conversation opened by its address says what is missing, and an answer is seen only as its newest words, and never as a picture alone', async ({ page, browser }) => {
  const f = new Fixture(), context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Show me.'), token = { Authorization: `Bearer ${f.token}` };
    await page.close();
    const phone = await context.newPage(); let blocked = (view?: string): boolean => view === 'none';
    const say = async (more = {}) => (await f.apply('fixture-codex', { operation: 'comment', thread, body: '', ...more })).key as string;
    const picture = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=', 'base64');
    const image = await (await phone.request.post(`${f.origin}/agent-company/api/images`, { data: picture, headers: token })).json();
    await say({ images: [image.id] });
    await phone.route('**/api/state', route => blocked(route.request().headers()['ac-view']) ? route.abort('connectionrefused') : route.continue());
    const recent = phone.getByRole('region', { name: 'Recent conversations' }), pane = phone.getByRole('complementary', { name: 'Selected conversation' }), tab = phone.getByRole('button', { name: 'Recent', exact: true });
    const unseen = async () => (await f.said(thread)).answer!.unseen;
    await f.openAuthenticated(phone, `/agent-company/other/${thread}`);
    await expect(pane.locator('article img')).toBeVisible();
    blocked = () => true;
    await tab.tap();
    await expect(recent).toContainText('Your messages could not be loaded. Trying again…');
    blocked = () => false;
    await expect(recent.locator('[data-recent]')).toHaveCount(1, { timeout: 20000 });
    await recent.locator('[data-recent]').tap();
    await expect(pane.locator('article img')).toBeVisible(); await phone.waitForTimeout(4000);
    expect(await unseen()).toBe(true);

    const reply = await say({ body: 'The old words.', in_reply_to: (await f.said(thread)).id });
    await phone.goto('about:blank');
    await f.openAuthenticated(phone, `/agent-company/other/${thread}`);
    await expect(pane).toContainText('The old words.');
    blocked = view => view === 'board';
    await f.apply('fixture-codex', { operation: 'amend', thread, comment: reply, body: 'The new words.', expected_digest: (await f.state()).comments.find(c => c.id === reply)!.source.snapshot });
    await tab.tap();
    await expect(recent.locator('[data-recent]')).toContainText('The new words.');
    await recent.locator('[data-recent]').tap();
    await expect(pane).toContainText('The old words.'); await phone.waitForTimeout(1000);
    expect(await unseen()).toBe(true);
    blocked = () => false;
    await expect(pane).toContainText('The new words.', { timeout: 20000 });
    await expect.poll(unseen).toBe(false);
  } finally { await context.close(); await f.close(); }
});

test('a tap on a waiting row opens its question under later messages, when the rest comes late too', async ({ browser }) => {
  const f = new Fixture(), context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Set it up', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const asked = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which day suits you?', options: ['Friday'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    await f.apply('fixture-codex', { operation: 'promise', thread, source: (await f.said(thread)).id, body: 'I will set it up.', deadline: '2099-12-20T00:00:00Z' });
    for (let n = 0; n < 12; n++) await f.apply('fixture-codex', { operation: 'comment', thread, body: `Note ${n} ${'word '.repeat(8000)}` });
    const phone = await context.newPage();
    await phone.route('**/api/state', async route => { if (route.request().headers()['ac-after']) await new Promise(done => setTimeout(done, 1500)); await route.continue().catch(() => {}); });
    await f.openAuthenticated(phone, '/agent-company/');
    await phone.getByRole('button', { name: 'Recent', exact: true }).tap();
    const row = phone.locator('[data-recent]');
    expect((await parts(row)).at(-1)).toMatch(/^Waiting for you · Promised by Dec 20, /);
    await row.tap();
    const question = phone.locator(`[data-decision-target="${asked}"]`);
    await expect(phone.locator('.pane-body')).toHaveAttribute('aria-busy', 'false', { timeout: 20000 });
    await expect.poll(() => question.evaluate(el => Math.abs(el.getBoundingClientRect().top - el.closest('.pane-body')!.getBoundingClientRect().top))).toBeLessThan(12);
  } finally { await context.close(); await f.close(); }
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
      turnOrigin: automated ? 'task-notification' : 'human', uuid, timestamp: new Date(Date.UTC(2026, 11, 8) + second * 1000).toISOString(),
      userType: 'external', entrypoint: 'cli', cwd: '/work/project', sessionId: 'test-fixture-codex', version: '2.1.337', gitBranch: 'main',
    });
    const log = join(f.directory, 'main.jsonl');
    const nothing = page.getByText('No messages from you yet.');
    await page.route('**/api/state', async route => { const response = await route.fetch(); if (response.status() !== 200) return route.fulfill({ response }); const view = await response.json(); if (view.recent) view.recent.said = []; await route.fulfill({ response, json: view }); });
    await f.openAuthenticated(page, '/agent-company/');
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    await expect(page.getByText(/Some terminal messages may be missing\.$/)).toBeVisible(); await expect(nothing).toHaveCount(0);
    await page.unrouteAll({ behavior: 'wait' });
    writeFileSync(log, [row('t1', 1, 'Say this in the terminal'), row('n1', 2, 'A delivery arrived', true)].join('\n') + '\n');
    execFileSync(binary, ['conversations', 'import', 'claude', f.store, log]);
    await page.reload();
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const terminal = page.locator('[data-recent-terminal]');
    await expect(terminal).toHaveCount(1);
    expect(await parts(terminal)).toEqual(['In the terminal', 'Say this in the terminal']);
    const box = await terminal.locator('.said').boundingBox(); expect(box!.x + box!.width).toBeLessThanOrEqual(390);
    await expect(page.locator('[data-recent]')).toHaveCount(1);
    expect(await parts(page.locator('[data-recent]'))).toEqual(['Said on the web', 'No answer yet · Reply due from main']);
    await expect(page.getByText('A delivery arrived')).toHaveCount(0);
    const later = (Date.now() - Date.UTC(2026, 11, 8)) / 1000;
    writeFileSync(log, Array.from({ length: 60 }, (_, n) => row(`later-${n}`, later + n, `Terminal order ${n}`)).join('\n') + '\n');
    execFileSync(binary, ['conversations', 'import', 'claude', f.store, log]);
    await expect(terminal.locator('summary')).toContainText('In the terminal, 50 messages', { timeout: 15000 });
    await expect(terminal.locator('summary .said'), 'the fold names the newest words').toHaveText('Terminal order 59');
    await expect(page.locator('[data-recent]'), 'a long run leaves the board message on the first screen').toBeInViewport({ ratio: 1 });
    expect(await page.evaluate(() => scrollY)).toBe(0);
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
    await expect(decision).toContainText('main decides');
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
    const relays = page.locator('[data-recent]').filter({ hasText: 'Not verified, relayed from' }), relay = (id: string) => page.locator(`[data-said="${id}"]`);
    await expect(relays).toHaveCount(3);
    const from = 'Not verified, relayed from ' + conversation;
    await expect.poll(() => parts(relay(one.id))).toEqual([from, 'Correction. Keep both legends.', expect.stringMatching(/^(● )?Map checked$/)]);
    expect(await parts(relay(two.id))).toEqual([from, 'Check the map. Keep the legend.', 'No answer yet · Reply due from main']);
    await expect(page.locator('[data-recent]').filter({ hasText: 'Map checked' })).toHaveCount(1);
    await expect(relays.filter({ hasText: 'Unrelated chatter' })).toHaveCount(0);
    const edited = relay(one.id);
    await expect(edited.locator('time')).toHaveAttribute('datetime', one.amended!.at);
    expect((await call({ ...corrected, previous_revision: 'edit', revision: 'A', text: 'Read the final legend.' })).isError).toBe(false);
    await expect.poll(() => parts(edited), { timeout: 15000 }).toEqual([from, 'Read the final legend.', 'No answer yet · Reply due from main']);
    await expect(relays.first()).toHaveAttribute('data-said', one.id);
    await expect(relays).toHaveCount(3);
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

test('finished work is marked seen by itself after the write could not reach the server', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const { goal, task } = await finishedTask(f, page, 'Mark this seen after the network returns.');
    await f.apply('fixture-codex', { operation: 'comment', thread: task, body: 'The last agent post' });
    let folds = 0;
    await page.route('**/api/conversation-fold', route => ++folds > 2 ? route.continue() : route.abort());
    await page.goto(`${f.origin}/agent-company/ac/mission:${goal}/${task}`);
    await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toBeVisible();
    await expect.poll(() => folds).toBe(1);
    await expect.poll(async () => (await f.thread(task)).done, { timeout: 20000 }).toBe(true);
    expect(folds).toBe(3);
  } finally { await f.close(); }
});

test('a board change does not hurry the retry of a write that could not reach the server', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const { goal, task } = await finishedTask(f, page, 'Mark this seen after the network returns.');
    await f.apply('fixture-codex', { operation: 'comment', thread: task, body: 'The last agent post' });
    let folds = 0;
    await page.route('**/api/conversation-fold', route => { folds++; return route.abort(); });
    await pauseClock(page);
    await page.goto(`${f.origin}/agent-company/ac/mission:${goal}/${task}`);
    await expect.poll(() => folds).toBe(1);
    await f.apply('commander', { operation: 'place_goal', mission: goal, area: 'board', previous: null, reason: 'Short label.', mission_revision: 1, display_title: 'A changed board' });
    await expect(async () => {
      await wake(page);
      await expect(page.getByRole('navigation', { name: 'Whiteboards' }).getByText('A changed board', { exact: true })).toBeVisible({ timeout: 500 });
    }).toPass();
    await page.clock.runFor(2999);
    expect(folds).toBe(1);
    await page.clock.runFor(1);
    await expect.poll(() => folds).toBe(2);
  } finally { await f.close(); }
});

test('a message on a phone keeps its name and options on one line, right above its text', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A request from a phone', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'An answer from a member' });
    const page = await context.newPage();
    await f.openAuthenticated(page, `/agent-company/other/${thread}`);
    const lines = page.locator('article.message');
    await expect(lines).toHaveCount(2);
    const gaps = await lines.evaluateAll(all => all.map(el => {
      const [name, options, text] = ['.meta strong', '.message-menu', '.prose'].map(part => el.querySelector(part)!.getBoundingClientRect());
      return { apart: Math.round(Math.abs(name.y + name.height / 2 - options.y - options.height / 2)), below: Math.round(text.top - options.bottom) };
    }));
    expect(gaps[1]).toEqual({ apart: 0, below: 0 });
    expect(gaps[0].apart).toBe(0);
    expect(gaps[0].below, 'only the small outcome line stands between').toBeLessThan(24);
  } finally { await context.close(); await f.close(); }
});
