import { test, expect, type Locator } from '@playwright/test';
import { Fixture, wake } from './workspace-fixture.ts';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import type { DeliveryAttempt } from '../src/delivery/input-status.ts';

async function expectUpdate(target: Locator, label: string) {
  await wake(target.page());
  await expect(target).toContainText(label);
}

test('latest input updates on both surfaces and does not inherit another attempt or local receipt', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const threadId = await f.say(page, 'The original input'); await f.zoom(page, 'Everything else', threadId);
    const snapshot = await f.state();
    const thread = snapshot.threads.find(t => t.id === threadId)!;
    const message = snapshot.comments.find(c => c.thread === threadId)!;
    thread.session = 'fixture-codex';
    snapshot.delivery.receivers = [];
    const attempt: DeliveryAttempt = { id: 'attempt', thread: threadId, session: thread.session, provider_session: 'test-fixture-codex', generation: thread.generation, messages: [{ id: message.id, digest: message.source.snapshot }], sent_at: new Date().toISOString(), seen_at: null };
    await page.route('**/api/state', route => route.fulfill({ json: snapshot }));
    const note = page.locator(`[data-thread="${threadId}"]`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    const check = async (label: string) => { await expect(note.getByLabel('Latest input delivery')).toContainText(label); await expect(pane.getByLabel('Latest input delivery')).toContainText(label); };
    const update = async (label: string) => {
      await wake(page);
      await expect(note.locator('h3')).toHaveText(message.body);
      await check(label);
    };
    await update('Waiting to deliver');
    snapshot.delivery.attempts.push({ ...attempt, id: 'other-receiver', session: 'another-session' }, { ...attempt, id: 'other-message', messages: [{ id: 'older', digest: 'older' }] }); message.body = 'Seen other attempts';
    await update('Waiting to deliver');
    snapshot.delivery.receivers.push({ session: thread.session, receiver: 'busy', label: 'Waiting: the receiver is not idle', detail: 'working', observed_at: new Date().toISOString() });
    await update('Waiting: the receiver is not idle · working');
    snapshot.delivery.attempts.push(attempt); message.acknowledged_by.push('fixture-codex');
    await update('Delivery attempted · receipt unconfirmed');
    attempt.hook = true; await update("Hook request recorded at "); delete attempt.hook;
    attempt.problem = 'overlord answered 500';
    await update('Delivery attempted · receipt unconfirmed · overlord answered 500');
    await pane.getByText('Delivery', { exact: true }).click();
    await expect(pane.getByLabel('Input delivery', { exact: true })).toContainText('Delivery attempted · receipt unconfirmed · overlord answered 500 attempt');
    attempt.problem = 'Not delivered: the refusal could not be taken back (database is locked)';
    await update('Not delivered: the refusal could not be taken back (database is locked)');
    await expect(pane.getByLabel('Input delivery', { exact: true })).toContainText('Not delivered: the refusal could not be taken back (database is locked) attempt');
    const status = (await note.getByLabel('Latest input delivery').textContent()) ?? '';
    expect(status.trim()).toBe('Latest message: Not delivered: the refusal could not be taken back (database is locked)');
    attempt.seen_at = new Date().toISOString();
    await update('Input observed for Codex worker');
    thread.session = 'fixture-claude'; message.body = 'Reassigned receiver';
    await update('Waiting to deliver');
    thread.session = 'fixture-codex'; message.body = 'Restored receiver';
    await update('Input observed for Codex worker');
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('A new message with unknown receipt');
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    await check('Message receipt unknown');
    await expect(note.getByLabel('Latest input delivery')).toContainText('Last saved message: Input observed for Codex worker');
    await page.reload();
    await check('Message receipt unknown');
  } finally { await f.close(); }
});

test('a provisional hold on an agent message can be refused before a later attempt reaches the input', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Work in progress');
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Check this work' });
    const snapshot = await f.state(), message = snapshot.comments.find(c => c.body === 'Check this work')!;
    const session = 'fixture-claude', messages = [{ id: message.id, digest: message.source.snapshot }], now = new Date().toISOString();
    const attempt: DeliveryAttempt = { id: 'first', thread, session, provider_session: 'test-fixture-claude', generation: 1, messages, sent_at: now, seen_at: null };
    message.acknowledged_by = [session];
    snapshot.delivery.attempts = [{ ...attempt, id: 'old', messages: [{ id: message.id, digest: 'old' }], seen_at: now }];
    await page.route('**/api/state', route => route.fulfill({ json: snapshot }));
    const row = page.getByRole('article', { name: 'Message from main', exact: true }).filter({ hasText: message.body });
    await wake(page);
    await row.getByLabel('Message options').click();
    const source = row.locator('.source .muted');
    await expect(source).toContainText('Receipt unconfirmed for Claude worker');
    snapshot.delivery.attempts.push(attempt);
    await expectUpdate(source, 'Delivery attempted · receipt unconfirmed');
    snapshot.delivery.attempts.pop(); message.acknowledged_by = [];
    const pending = { thread, session, count: 1 };
    const receiver = { session, receiver: 'ready', label: 'Waiting to deliver', detail: 'input is not clear', observed_at: now, refused: messages };
    for (const other of [
      { pending: { ...pending, thread: 'elsewhere' }, receiver },
      { pending: { ...pending, session: 'fixture-codex' }, receiver },
      { pending, receiver: { ...receiver, refused: [{ ...messages[0], digest: 'old' }] } },
      { pending, receiver: { ...receiver, refused: [{ ...messages[0], id: 'other' }] } },
    ]) {
      snapshot.delivery.pending = [pending]; snapshot.delivery.receivers = [receiver];
      await expectUpdate(source, 'Claude worker · Waiting to deliver · input is not clear');
      snapshot.delivery.pending = [other.pending]; snapshot.delivery.receivers = [other.receiver];
      await expectUpdate(source, 'No receipt confirmed');
    }
    snapshot.delivery.pending = []; snapshot.delivery.receivers = [receiver]; message.acknowledged_by = [session];
    snapshot.delivery.attempts.push({ ...attempt, id: 'second', seen_at: now });
    await expectUpdate(source, 'Input observed for Claude worker');
    await expect(source).not.toContainText('input is not clear');
  } finally { await f.close(); }
});

test('the real controller changes the visible message state without navigation', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'A real controller input'); await f.zoom(page, 'Everything else', thread);
    await f.enroll();
    const note = page.locator(`[data-thread="${thread}"]`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    const check = async (label: string) => { await expect(note.getByLabel('Latest input delivery')).toContainText(label); await expect(pane.getByLabel('Latest input delivery')).toContainText(label); };
    await check('Not delivered: AC_OVERLORD is not set');
    await f.read('fixture-codex', (await f.state()).comments.find(c => c.thread === thread)!);
    await check('Receipt unconfirmed for main');
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'A separately posted reply' });
    await expect(pane.getByText('A separately posted reply')).toBeVisible();
    await check('Receipt unconfirmed for main');
  } finally { await f.close(); }
});

test('main relief retains the actual receipt and shows who still owes a reply', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'One delivery, one outstanding reply');
    await f.enroll();
    const message = (await f.state()).comments.find(c => c.thread === thread)!;
    await f.read('fixture-codex', message);
    const status = page.getByRole('complementary', { name: 'Selected conversation' }).getByLabel('Latest input delivery');
    await expectUpdate(status, 'Receipt unconfirmed for main');
    await f.apply('fixture-claude', { operation: 'bind', commission: (await f.state()).commissions[0].id, generation: 1, session: 'fixture-claude', reason: 'Relief', evidence: [{ reference: 'fixture', observation: 'Enrolled successor' }] });
    await expectUpdate(status, 'Previous main receipt · reply due');
    const original = page.getByRole('complementary', { name: 'Selected conversation' }).getByRole('article').first();
    await expect(original.getByText('Source & delivery')).toBeHidden();
    await original.getByLabel('Message options').click();
    await expect(original.getByText('Original human message · Acknowledged by former main')).toBeVisible();
    await original.getByLabel('Message options').click();
    await expect(original.getByText('Source & delivery')).toBeHidden();
    await f.apply('fixture-claude', { operation: 'comment', thread, body: 'The successor has replied.' });
    await wake(page);
    await expect(status).not.toContainText('reply due');
    await expect(status).toContainText('Previous main receipt');
    await f.apply('commander', { operation: 'amend', thread, comment: message.id, body: 'A changed instruction' });
    await expectUpdate(status, 'Not delivered: AC_OVERLORD is not set');
  } finally { await f.close(); }
});

test('a prior unobserved send keeps its uncertainty and the reply obligation', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'A send whose outcome is uncertain');
    await f.enroll();
    const view = await f.state();
    const message = view.comments.find(c => c.thread === thread)!;
    message.acknowledged_by = ['fixture-claude'];
    const prior = { thread, digest: 'older', session: 'fixture-claude', attempt: 'earlier', evidence: 'acknowledged' as 'acknowledged' | 'sent' | 'seen' | 'hook' };
    const attempt: DeliveryAttempt = { id: prior.attempt, session: prior.session, provider_session: 'test-fixture-claude', generation: 1, thread, messages: [{ id: message.id, digest: message.source.snapshot }], sent_at: new Date().toISOString(), seen_at: null };
    view.delivery.pending = []; view.delivery.receivers = [{ session: 'fixture-codex', receiver: 'busy', label: 'Waiting for successor', detail: '', observed_at: attempt.sent_at }];
    view.delivery.prior_main = { [message.id]: prior };
    view.delivery.attempts.push(attempt);
    await page.route('**/api/state', route => route.fulfill({ json: view }));
    const status = page.getByRole('complementary', { name: 'Selected conversation' }).getByLabel('Latest input delivery');
    await expectUpdate(status, 'Waiting for successor');
    prior.digest = message.source.snapshot; prior.evidence = 'sent';
    await expectUpdate(status, 'Previous main · Delivery attempted · receipt unconfirmed · reply due');
    const original = page.getByRole('complementary', { name: 'Selected conversation' }).getByRole('article').first();
    await original.getByLabel('Message options').click();
    await expect(original.getByText('Claude worker · Delivery attempted · receipt unconfirmed')).toBeVisible();
    await original.getByLabel('Message options').click();
    attempt.problem = 'overlord answered 500';
    await expectUpdate(status, 'Delivery attempted · receipt unconfirmed · overlord answered 500 · reply due');
    attempt.seen_at = new Date().toISOString();
    prior.evidence = 'seen';
    await expectUpdate(status, 'Previous main · Input observed for Claude worker · reply due');
    attempt.seen_at = null; attempt.hook = true; prior.evidence = 'hook';
    await expectUpdate(status, "Hook request recorded at");
  } finally { await f.close(); }
});

test('a pre-commit poll cannot replace the saved indication before a post-commit observation', async ({ page, browserName }) => {
  test.setTimeout(45000);
  const f = new Fixture();
  let releaseOld = () => {}; let releaseNew = () => {};
  const oldGate = new Promise<void>(resolve => { releaseOld = resolve; });
  const newGate = new Promise<void>(resolve => { releaseNew = resolve; });
  let first = true; let oldStarted = () => {}; let newStarted = () => {};
  const oldRequest = new Promise<void>(resolve => { oldStarted = resolve; });
  const newRequest = new Promise<void>(resolve => { newStarted = resolve; });
  try {
    await f.start(); await f.connect(page); const thread = await f.say(page, 'Earlier input'); await f.zoom(page, 'Everything else', thread);
    await page.route('**/api/state', async route => {
      // WebKit cannot fulfill a routed 304. Hold the same pre-commit state as a full response.
      const reply = browserName === 'webkit' ? { json: (await f.state()) } : { response: await route.fetch() };
      if (first) { first = false; oldStarted(); await oldGate; }
      else { newStarted(); await newGate; }
      await route.fulfill(reply);
    });
    await oldRequest;
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('New saved input');
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    const note = page.locator(`[data-thread="${thread}"]`).getByLabel('Latest input delivery');
    await expect(note).toContainText('Message saved; waiting for workspace update');
    releaseOld(); await newRequest;
    await expect(note).toContainText('Message saved; waiting for workspace update');
    await expect(note).toContainText('Last saved message:');
    releaseNew();
    await expect(note).not.toContainText('Message saved; waiting for workspace update');
    await expect(page.getByText('New saved input', { exact: true }).last()).toBeVisible();
  } finally { releaseOld(); releaseNew(); await f.closeRouted(page); }
});

test('lost response keeps the prior message status even after the new message appears', async ({ page }) => {
  test.setTimeout(45000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const thread = await f.say(page, 'Earlier input');
    await f.enroll();
    const earlier = (await f.state()).comments.find(c => c.thread === thread)!;
    await f.read('fixture-codex', earlier);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane.getByLabel('Latest input delivery')).toContainText('Receipt unconfirmed for main');
    await page.route('**/api/commands', async route => { await route.fetch(); await route.abort('failed'); }, { times: 1 });
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('Committed with lost receipt');
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    await expect(pane.getByText('Committed with lost receipt')).toBeVisible();
    await expect(pane.getByLabel('Latest input delivery')).toContainText('Message receipt unknown');
    await expect(pane.getByRole('article').filter({ hasText: 'Earlier input' }).getByLabel('Message delivery')).toContainText('Receipt unconfirmed for main');
  } finally { await f.close(); }
});

test('long card title and waiting reason remain readable at both depths and widths', async ({ page }) => {
  test.setTimeout(45000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const threadId = await f.say(page, 'A very long original message title that should remain readable even while delivery recovery requires careful attention'); await f.zoom(page, 'Everything else', threadId);
    const snapshot = await f.state(); const thread = snapshot.threads.find(t => t.id === threadId)!;
    thread.session = 'fixture-codex';
    snapshot.delivery.receivers = [{ session: thread.session, receiver: 'ambiguous', label: 'Waiting: more than one pane runs the registered session', detail: '', observed_at: new Date().toISOString() }];
    await page.route('**/api/state', route => route.fulfill({ json: snapshot }));
    await expect(page.locator(`[data-thread="${threadId}"]`).getByLabel('Latest input delivery')).toContainText('more than one pane runs');
    await expect(page.locator(`[data-thread="${threadId}"] .summary`)).toContainText('readable even while delivery');
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('Pending local input');
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    await page.getByRole('button', { name: 'Close conversation' }).click();
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 1000 });
      for (const depth of ['Working']) {
        const card = page.locator(`[data-thread="${threadId}"]`);
        const fits = await card.evaluate((el, mode) => {
          const title = el.querySelector('h3')!; const status = el.querySelector('[aria-label="Latest input delivery"]')!;
          const bounds = el.getBoundingClientRect(); const t = title.getBoundingClientRect(); const s = status.getBoundingClientRect();
          return t.height >= 14 && (mode === 'Overview' || el.querySelector('h3')!.scrollHeight <= t.height + 1) && s.bottom <= bounds.bottom && s.top >= bounds.top && status.scrollHeight <= s.height + 1;
        }, depth);
        expect(fits, `${width} ${depth}`).toBe(true);
      }
    }
  } finally { await f.close(); }
});

test('a rejected submission clears pending and reports the rejection while the message stays written', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); await f.say(page, 'Existing message');
    await page.route('**/api/commands', route => route.fulfill({ status: 422, json: { error: 'Fixture rejected this input' } }), { times: 1 });
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('Keep the rejected draft');
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    await expect(page.getByText('Fixture rejected this input')).toBeVisible();
    const kept = page.getByRole('group', { name: 'Written message', exact: true });
    await expect(kept).toContainText('Written; not sent');
    await kept.getByRole('button', { name: 'Edit', exact: true }).click();
    const edit = page.getByRole('textbox', { name: 'Edit written message', exact: true });
    await expect(edit).toHaveValue('Keep the rejected draft');
    await expect(edit).toBeEditable();
  } finally { await f.close(); }
});

test('a new comment on accepted work is tracked separately from completion', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); await f.say(page, 'Initial standing instruction'); await f.enroll();
    const opened = await f.apply('fixture-codex', { operation: 'open', title: 'Completed earlier work', body: 'Original task', requirements: 'Preserve the accepted result.', session: 'fixture-codex', consumer: 'commander' });
    const thread = opened.result.object;
    const taken = await f.apply('fixture-codex', { operation: 'take', task: thread, expected: (await f.thread(thread)).basis.task!.expected });
    const reported = await f.apply('fixture-codex', { operation: 'report', task: thread, expected: (await f.thread(thread)).basis.task!.expected, sortie: taken.result.key, summary: 'An accepted result.', evidence: [{ reference: 'fixture', observation: 'Original task completed.' }] });
    await f.apply('commander', { operation: 'assess', task: thread, expected: (await f.thread(thread)).basis.task!.expected, report: reported.result.key, verdict: 'accept', summary: 'Accepted earlier work.', evidence: [{ reference: 'fixture', observation: 'Counterexample: The earlier message is missing.\nRuled out by reading its source event.' }] });
    await page.getByRole('button', { name: 'Close conversation' }).click();
    await f.zoom(page, 'Completed earlier work');
    // The finished task is folded by fact; open it to add a new question.
    await expect(page.getByRole('button', { name: '✓ Done · Completed earlier work', exact: true })).toBeVisible();
    await page.getByRole('button', { name: '✓ Done · Completed earlier work', exact: true }).click();
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('A new question after completion');
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true }).click();
    await expect.poll(async () => (await f.thread(thread)).status.label).toBe('Work · Complete');
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    const check = async (label: string) => { await expect(pane.getByLabel('Latest input delivery')).toContainText(label); };
    await check('Not delivered: AC_OVERLORD is not set');
    await f.read('fixture-codex', (await f.state()).comments.at(-1)!);
    await check('Receipt unconfirmed for main');
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'A separate answer to the new question' });
    await expect(pane.getByText('A separate answer to the new question')).toBeVisible();
    expect((await f.thread(thread)).status.label).toBe('Work · Complete');
    await expect.poll(async () => (await f.thread(thread)).done).toBe(true);
  } finally { await f.close(); }
});

test('a decision shows main and owner delivery independently beside the answer on a phone', async ({ page }, info) => {
  test.setTimeout(45000);
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start(); await f.connect(page);
    const id = await f.say(page, 'Owner only');
    await f.enroll();
    const asked = await f.apply('fixture-codex', { operation: 'question', thread: id, basis: (await f.thread(id)).basis, body: 'Which boundary?', options: [], respondent: 'commander', affects: [], supersedes: null });
    await f.apply('commander', { operation: 'answer', thread: id, question: asked.key, basis: asked.result.response_basis, body: 'The whole first use' });
    const view = await f.state();
    const answer = view.comments.at(-1)!;
    const main = view.main_brief!.main_session!;
    const owner = 'fixture-claude';
    view.threads.find(t => t.id === id)!.session = owner;
    answer.acknowledged_by = [owner];
    view.delivery.pending = [{ thread: id, session: main, count: 1, commander: [answer.id] }];
    const now = new Date().toISOString();
    const receiver = { session: main, receiver: 'busy', label: 'Waiting: the receiver is not idle', detail: 'working', observed_at: now };
    view.delivery.receivers = [receiver];
    await page.route('**/api/state', route => route.fulfill({ json: view }));
    const mine = page.getByRole('article', { name: 'Message from You', exact: true });
    const receipt = mine.filter({ hasText: answer.body }).getByLabel('Latest input delivery');
    await expectUpdate(receipt, 'Main · Waiting: the receiver is not idle · working');
    await expect(receipt).toContainText('Receipt unconfirmed for Claude worker');
    await expect(mine.filter({ hasText: 'Owner only' })).not.toContainText('working');
    receiver.receiver = 'unanswered'; receiver.label = 'Waiting: overlord did not answer'; receiver.detail = '';
    await expectUpdate(receipt, 'overlord did not answer');
    const messages = [{ id: answer.id, digest: answer.source.snapshot }];
    view.delivery.receivers = [{ ...receiver, receiver: 'ready', label: 'Waiting to deliver', detail: 'overlord: agent input is not clear', refused: messages }];
    await expectUpdate(receipt, 'input is not clear');
    const nearby = view.comments[0];
    view.delivery.pending = [{ thread: id, session: main, count: 2, commander: [nearby.id, answer.id] }];
    view.delivery.receivers[0].refused = [...messages, { id: nearby.id, digest: 'older-text' }];
    const other = mine.filter({ hasText: 'Owner only' }).getByLabel('Message delivery');
    await expectUpdate(other, 'Main · Waiting to deliver');
    await expect(other).not.toContainText('input is not clear');
    await receipt.scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath('waiting.png') });
    view.delivery.pending = [];
    view.delivery.attempts.push({ id: 'sent', thread: id, session: main, provider_session: 'provider', generation: 1, messages, sent_at: now, seen_at: now });
    await expectUpdate(receipt, 'Input observed for main');
    await expect(receipt).not.toContainText('input is not clear');
    await page.screenshot({ path: info.outputPath('recovered.png') });
  } finally { await f.close(); }
});

test('a stale phone board never offers the previous login’s drafts and recovers the new owner’s drafts', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Shared conversation', session: 'fixture-codex' })).result.thread;
    const opener = (await f.state()).comments.find(c => c.thread === thread)!;
    await f.apply('commander', { operation: 'amend', thread, comment: opener.id, body: 'Corrected opener' });
    for (const label of ['Earlier', 'Middle', 'Latest']) {
      await f.apply('commander', { operation: 'comment', thread, body: label + ' history ' + 'x'.repeat(40000) });
    }
    const middle = page.getByRole('article').filter({ hasText: 'Middle history' });
    await f.keep('commander', 'mine', 0, { operation: 'comment', thread, body: 'First private draft' });
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Another conversation', session: null })).result.thread;
    await f.keep('commander', 'elsewhere', 0, { operation: 'comment', thread: other, body: 'Third private draft' });
    await f.keep('fixture-codex', 'theirs', 0, { operation: 'comment', thread, body: 'Second private draft' });
    await page.setViewportSize({ width: 390, height: 844 });
    await f.openAuthenticated(page, `/agent-company/other/${thread}`);
    const written = page.getByRole('group', { name: 'Written message', exact: true });
    await expect(written).toContainText('First private draft');
    await expect(middle).toHaveCount(1);
    let initial: Record<string, string> | undefined;
    await page.route('**/api/state', route => route.fulfill({ status: 401 }), { times: 1 });
    await wake(page); await expect(page.getByLabel('Access key', { exact: true })).toBeVisible();
    let stale = true, pending = false, changes = 0;
    await page.route('**/api/state', async route => {
      const headers = route.request().headers();
      initial ??= headers;
      expect(headers['ac-scope']).toBe('other');
      if (headers['if-none-match'] === '"held"') return route.fulfill({ status: 304, headers: { etag: '"held"' } });
      const response = await route.fetch(), body = response.status() === 200 ? await response.json() : {};
      if (body.change) changes++;
      pending = body.change ? body.change.o.screen_pending?.v ?? pending : body.screen_pending;
      await route.fulfill({ response, headers: { ...response.headers(), etag: pending ? response.headers().etag : '"held"', 'ac-stale': stale ? '1' : '0' } });
    });
    const key = await readFile(join(f.store, 'credentials/fixture-codex.key'), 'utf8');
    await page.getByLabel('Access key', { exact: true }).fill(key.trim());
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toBeVisible();
    await expect(written).toHaveCount(0);
    const send = page.getByRole('form', { name: 'Message composer', exact: true }).getByRole('button', { name: 'Send', exact: true });
    await expect(send).toBeDisabled();
    await expect(send).toHaveAccessibleDescription('Send 0 · Ctrl / ⌘ + Shift + Enter');
    await expect(middle).toHaveCount(1);
    expect(initial?.['ac-base']).toBe('none');
    expect(initial?.['ac-after']).toBeUndefined();
    expect(initial?.['ac-after-amendment']).toBe('0');
    stale = false;
    await wake(page);
    await expect(written).toContainText('Second private draft');
    await expect(send).toBeEnabled();
    await expect(send).toHaveAccessibleDescription('Send 1 · Ctrl / ⌘ + Shift + Enter');
    expect(changes).toBeGreaterThan(0);
    expect((await f.state()).drafts?.map(d => d.id)).toEqual(['mine', 'elsewhere']);
  } finally { await f.closeRouted(page); }
});

test('a phone rereads a stale first view at once, so an answered decision does not stay waiting', async ({ page, browser }) => {
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Choose a day.');
    await f.enroll();
    const question = (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which day?', options: ['Friday'], respondent: 'commander', affects: [], supersedes: null })).key as string;
    const view = () => fetch(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}`, 'AC-View': 'first' } });
    let before = '';
    await expect.poll(async () => { before = await (await view()).text(); return before.includes('Which day?'); }).toBe(true);
    const asked = (await f.state()).questions.find(q => q.id === question)!;
    await f.apply('commander', { operation: 'answer', thread, question, basis: asked.response_basis, body: 'Friday' });
    await expect.poll(async () => (await (await view()).json()).decisions.length).toBe(0);
    const touch = await phone.newPage();
    await touch.clock.install();
    await touch.goto(`${f.origin}/agent-company/`);
    await touch.getByLabel('Access key', { exact: true }).fill(f.token);
    await touch.clock.pauseAt(Date.now() + 60000);
    await touch.route('**/api/state', route => route.fulfill({ body: before, contentType: 'application/json', headers: { ETag: '"before"', 'AC-Stale': '1' } }), { times: 1 });
    await touch.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(touch.getByText('No decision is waiting for you.')).toBeVisible();
  } finally { await phone.close(); await f.close(); }
});

test('a hold recorded after two long messages stays unconfirmed on the older one, open or closed', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'The first request.');
    await f.enroll();
    await f.apply('commander', { operation: 'comment', thread, body: 'Read this one.' });
    for (const n of [1, 2]) await f.apply('fixture-codex', { operation: 'comment', thread, body: `Long ${n} ${'x'.repeat(40000)}` });
    const row = (body: string) => page.getByRole('article').filter({ hasText: body }).filter({ has: page.getByLabel('Message options') }).last();
    const receipt = (body: string) => row(body).locator('.source .muted').first();
    const acknowledge = async (body: string) => {
      const message = (await f.state()).comments.find(c => c.body === body)!;
      await f.apply('fixture-codex', { operation: 'acknowledge', thread, comment: message.id, digest: message.source.snapshot });
    };
    await wake(page);
    await expect(row('Long 2')).toBeVisible();
    await expect(receipt('Read this one.')).toContainText('Not delivered: AC_OVERLORD is not set');
    await acknowledge('Read this one.');
    await wake(page);
    await expect(receipt('Read this one.')).toContainText('Receipt unconfirmed for main');
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await acknowledge('The first request.');
    await wake(page);
    await page.locator(`article[data-thread="${thread}"] .note-content`).click();
    await expect(receipt('Read this one.')).toContainText('Receipt unconfirmed for main');
    await expect(receipt('The first request.')).toContainText('Receipt unconfirmed for main');
  } finally { await f.close(); }
});

test('an older cached board never takes back a correction the phone already read', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Shared conversation', session: 'fixture-codex' })).result.thread as string;
    const said = (await f.apply('commander', { operation: 'comment', thread, body: 'Meet on Friday.' })).key as string;
    for (const n of [1, 2]) await f.apply('fixture-codex', { operation: 'comment', thread, body: `Long ${n} ${'x'.repeat(40000)}` });
    await page.setViewportSize({ width: 390, height: 844 });
    await f.openAuthenticated(page, '/agent-company/other');
    const note = page.locator(`article[data-thread="${thread}"] .note-content`);
    await expect(note).toBeVisible();
    const old = await (await fetch(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}`, 'AC-View': 'board', 'AC-Refresh': '1', 'AC-Scope': 'other' } })).text();
    expect(old).toContain('Meet on Friday.');
    await f.apply('commander', { operation: 'amend', thread, comment: said, body: 'Meet on Monday.' });
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await note.click();
    await expect(pane.getByText('Meet on Monday.')).toBeVisible();
    await expect(pane.getByRole('article').filter({ hasText: 'Long 1' })).toHaveCount(1);
    let replayed = 0;
    await page.route('**/api/state', route => { if (route.request().headers()['ac-thread']) return route.continue(); replayed++; return route.fulfill({ body: old, contentType: 'application/json', headers: { ETag: '"old"', 'AC-Stale': '1' } }); });
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await expect.poll(() => replayed).toBeGreaterThan(1);
    await note.click();
    await wake(page);
    await page.waitForTimeout(1500);
    await wake(page);
    await expect(pane.getByText('Meet on Monday.')).toBeVisible();
    await expect(pane.getByText('Meet on Friday.', { exact: true })).toBeHidden();
  } finally { await f.closeRouted(page); }
});
