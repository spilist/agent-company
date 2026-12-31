import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { test, expect, type Locator, type Page } from '@playwright/test';
import { echo } from '../src/threads/compose.generated.ts';
import { Fixture, wake } from './workspace-fixture.ts';
import { message, open, pane, send, shot, started } from './comment-fixture.ts';

const saving = echo(false, false, false, false, true);
const sending = echo(false, false, true, true, false);
const unknown = echo(false, false, true, false, false);
const saved = echo(false, true, false, false, false);

function gate() {
  let release!: () => void;
  const wait = new Promise<void>(done => release = done);
  return { wait, release };
}

test('a handoff receipt waits for the edited text on an open conversation', async ({ page }, info) => {
  const f = new Fixture(), edited = gate();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, session: null, body: 'First meeting' })).result.thread as string;
    await f.enroll();
    const before = await f.state(), original = before.comments.find(c => c.thread === thread)!;
    await f.apply('commander', { operation: 'amend', thread, comment: original.id, body: 'Second meeting' });
    const correction = (await f.state()).comments.find(c => c.id === original.id)!;
    await f.read('fixture-codex', correction);
    await f.apply('fixture-claude', { operation: 'bind', commission: before.commissions[0].id, generation: 1, session: 'fixture-claude', reason: 'Relief', evidence: [{ reference: 'fixture', observation: 'Enrolled successor' }] });
    const endpoint = f.origin + '/agent-company/api/state';
    const headers = { Authorization: `Bearer ${f.token}`, 'AC-View': 'board', 'AC-Refresh': '1', 'AC-Thread': thread };
    const after = await (await fetch(endpoint, { headers })).json();
    let started = false, partial = true;
    await page.route(endpoint, async route => {
      if (!started) return route.fulfill({ json: before });
      if (partial) {
        partial = false;
        return route.fulfill({ json: { ...after, comments: [], screen_pending: true } });
      }
      await edited.wait;
      return route.fulfill({ json: after });
    });
    await f.openAuthenticated(page, `/agent-company/other/${thread}`);
    const row = pane(page).getByRole('article', { name: 'Message from You', exact: true });
    const source = row.locator('.source'), status = row.getByLabel('Latest input delivery');
    await row.getByLabel('Message options').click();
    await expect(source.locator('code')).toHaveText([original.id, original.source.snapshot]);
    await source.scrollIntoViewIfNeeded();
    await shot(page, info, 'handoff-source-before-edit');
    started = true;
    await wake(page);
    await expect(pane(page).getByText('Loading the rest of this conversation…').first()).toBeVisible();
    await expect(row).toContainText('First meeting');
    await expect(source).toContainText('No receipt confirmed');
    await expect(status).not.toContainText('Previous main receipt');
    edited.release();
    await expect(row).toContainText('Second meeting');
    await expect(status).toContainText('Previous main receipt · reply due');
    await expect(source).toContainText('Edited human message · Acknowledged by former main');
    await expect(source.locator('code')).toHaveText([original.id, correction.amended!.digest, original.source.snapshot]);
    await source.scrollIntoViewIfNeeded();
    await shot(page, info, 'handoff-source-after-edit');
  } finally { edited.release(); await f.closeRouted(page); }
});

test('a full question shown over an older preview does not inherit its observation', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const session = 'fixture-codex', prefix = 'Agenda item. '.repeat(42);
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, session, body: 'Schedule' })).result.thread as string;
    const id = (await f.apply('commander', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: prefix + 'Meet on Friday?', options: [], respondent: session, affects: [], supersedes: null })).key as string;
    const endpoint = f.origin + '/agent-company/api/state';
    const headers = { Authorization: `Bearer ${f.token}`, 'AC-View': 'board', 'AC-Refresh': '1' };
    const board = await (await fetch(endpoint, { headers })).json();
    await f.apply('commander', { operation: 'amend', thread, comment: id, body: prefix + 'Meet on Monday?' });
    const after = await f.state(), corrected = after.comments.find(c => c.id === id)!;
    const now = new Date().toISOString();
    const attempt = { id: 'original', session, provider_session: 'test-fixture-codex', thread, generation: 1, messages: [{ id, digest: corrected.source.snapshot }], sent_at: now, seen_at: now };
    after.delivery.attempts.push(attempt);
    let view = { ...after, comments: board.comments };
    await page.route(endpoint, route => route.fulfill({ json: view }));
    await f.openAuthenticated(page, `/agent-company/other/${thread}`);
    const row = pane(page).locator(`[data-decision-target="${id}"]`), source = row.locator('.source');
    await expect(row).toHaveAttribute('data-preview', 'true');
    await expect(row).toContainText('Meet on Monday?');
    await row.getByLabel('Message options').click();
    await expect(source).toContainText('Receipt unconfirmed for the displayed question');
    await expect(source.locator('code')).toHaveText([id]);
    await expect(row).not.toContainText('Input observed');
    view = after;
    await wake(page);
    await expect(source.locator('code')).toHaveText([id, corrected.amended!.digest, corrected.source.snapshot]);
    await expect(row).not.toContainText('Input observed');
    after.delivery.attempts.push({ ...attempt, id: 'correction', messages: [{ id, digest: corrected.amended!.digest }] });
    await wake(page);
    await expect(row.getByLabel('Latest input delivery')).toContainText('Input observed for Codex worker');
    await expect(source).toContainText('Input observed for Codex worker');
  } finally { await f.closeRouted(page); }
});

const y = async (item: Locator) => (await item.boundingBox())!.y;
const gap = (body: Locator) => body.evaluate(el => el.scrollHeight - el.clientHeight - el.scrollTop);
async function refresh(page: Page) {
  const response = page.waitForResponse('**/api/state');
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await response;
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
}

async function losePostReceipt(page: Page, f: Fixture) {
  const sent: unknown[] = [];
  const form = await f.fresh(page);
  await page.route('**/api/commands', async route => {
    sent.push(route.request().postDataJSON());
    if (sent.length > 1) return route.continue();
    expect((await route.fetch()).ok()).toBe(true);
    await route.abort('failed');
  });
  await form.getByRole('textbox').fill('Lost post');
  await form.locator('button.send').click();
  await expect(page.getByRole('button', { name: 'Retry saved submission' })).toBeEnabled();
  expect((await f.state()).comments.filter(c => c.body === 'Lost post')).toHaveLength(1);
  return sent;
}

test('retrying from a different board leaves that board open', async ({ page }) => {
  const f = await started(page);
  try {
    const sent = await losePostReceipt(page, f);
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();
    const request = page.getByRole('textbox', { name: 'New request', exact: true });
    await request.fill('New request in progress');
    const url = page.url();
    await page.getByRole('button', { name: 'Retry saved submission' }).click();
    await expect(page.getByRole('form', { name: 'New request composer' }).locator('button.send')).toBeEnabled();
    await refresh(page);
    await expect(page).toHaveURL(url);
    await expect(pane(page)).toHaveCount(0);
    await expect(request).toHaveValue('New request in progress');
    expect(sent).toEqual([sent[0], sent[0]]);
    expect((await f.state()).comments.filter(c => c.body === 'Lost post')).toHaveLength(1);
  } finally { await f.close(); }
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test('three images and text stay in Conversation from Send through observation', async ({ page }, info) => {
    const f = await started(page);
    const draft = gate(), post = gate(), state = gate();
    try {
      await open(page, 'Alpha plan');
      const box = pane(page).locator('.pane-body');
      const log = pane(page).getByRole('region', { name: 'Conversation' });
      const preview = log.getByRole('article', { name: 'Outgoing message' });
      const files = [];
      for (const size of [240, 250, 260]) files.push({ name: `image-${size}.png`, mimeType: 'image/png', buffer: await page.screenshot({ clip: { x: 0, y: 0, width: size, height: size } }) });
      await pane(page).getByLabel('Attach images').setInputFiles(files);
      await expect(pane(page).getByAltText('Attached', { exact: true })).toHaveCount(3);
      await message(page).fill('Inspect these together');
      const trace: string[] = [];
      await page.route('**/api/drafts/*', async route => { trace.push('draft'); await draft.wait; trace.push('release'); await route.continue(); });
      await page.route('**/api/commands', async route => { trace.push('command'); await post.wait; await route.continue(); });
      await page.route('**/api/state', async route => { await state.wait; await route.continue(); });
      const requested = page.waitForRequest('**/api/commands');
      await send(page).click();
      await expect(preview.getByRole('status')).toHaveText(saving);
      await expect(preview.getByText('Inspect these together')).toBeInViewport();
      await expect(preview.getByRole('img')).toHaveCount(3);
      await expect(pane(page).getByText('Inspect these together')).toHaveCount(1);
      await message(page).fill('Next draft');
      const input = await y(message(page));
      await expect(send(page).getByRole('tooltip')).toBeHidden();
      draft.release();
      await requested;
      await expect(preview.getByRole('status')).toHaveText(sending);
      await expect(preview).toBeInViewport();
      await expect(page.locator('[data-thread] .kept, .send sup, .send-written')).toHaveCount(0);
      await shot(page, info, 'sending');
      post.release();
      await expect(preview.getByRole('status')).toHaveText(saved);
      await expect(log.getByText('Inspect these together')).toBeInViewport();
      state.release();
      await expect(preview).toHaveCount(0);
      await expect(log.getByText('Inspect these together')).toHaveCount(1);
      await expect(log.getByRole('img').last()).toBeInViewport();
      await expect.poll(() => gap(box)).toBeLessThanOrEqual(1);
      await expect(message(page)).toBeFocused();
      await expect(message(page)).toHaveValue('Next draft');
      expect(await y(message(page))).toBeCloseTo(input, 0);
      expect(trace).toEqual(['draft', 'release', 'command']);
    } finally { draft.release(); post.release(); state.release(); await f.close(); }
  });

  test('reading survives refresh, late image, incoming and outgoing messages until an explicit jump', async ({ page }, info) => {
    const f = await started(page);
    const image = gate(), post = gate();
    try {
      const snapshot = await f.state();
      const first = snapshot.comments[0];
      const photo = await page.screenshot({ clip: { x: 0, y: 0, width: 320, height: 260 } });
      const requested = page.waitForRequest('**/api/images/delayed');
      await page.route('**/api/images/*', async route => { await image.wait; await route.fulfill({ body: photo, contentType: 'image/png' }); });
      first.images = [{ id: 'delayed', mime: 'image/png', size: photo.length }];
      const append = (body: string) => snapshot.comments.push({ ...first, images: [], actor: 'fixture-codex', body, id: crypto.randomUUID(), recorded_at: new Date().toISOString() });
      for (let i = 0; i < 22; i++) append(`History ${i}`);
      await page.route('**/api/state', async route => route.fulfill({ json: { ...snapshot, drafts: (await f.state()).drafts } }));
      await open(page, 'Alpha plan');
      await refresh(page);
      const box = pane(page).locator('.pane-body');
      const log = box.locator('.conversation');
      const reading = log.getByText('History 3', { exact: true });
      const jump = pane(page).getByRole('button', { name: /New messages/ });
      await expect(log.getByText('History 21')).toBeInViewport();
      // Visit the attachment, then read below it while the download is pending.
      await box.evaluate(el => { el.scrollTop = 0; });
      await requested;
      await reading.evaluate(el => el.scrollIntoView({ block: 'start' }));
      await expect(reading).toBeInViewport();
      await message(page).fill('Keep typing here');
      const before = await y(reading);
      const stable = async () => {
        await expect(reading).toBeInViewport();
        expect(await y(reading)).toBeCloseTo(before, 0);
        await expect(message(page)).toBeFocused();
      };
      snapshot.comments[1].body = 'Changed elsewhere';
      await refresh(page);
      await stable();
      await expect(jump).toHaveCount(0);
      image.release();
      await expect(log.getByRole('img')).toBeVisible();
      await expect.poll(() => log.getByRole('img').evaluate(el => el.clientHeight)).toBeGreaterThan(200);
      await stable();
      append('A new reply');
      await refresh(page);
      await expect(jump).toBeInViewport();
      await stable();
      await shot(page, info, 'reading');
      await page.route('**/api/commands', async route => { await post.wait; await route.continue(); });
      const request = page.waitForRequest('**/api/commands');
      await message(page).press('Control+Shift+Enter');
      await expect(pane(page).getByRole('button', { name: /Sending/ })).toBeInViewport();
      await stable();
      await message(page).fill('Unfinished');
      const key = (await request).postDataJSON().key;
      snapshot.comments.push({ ...first, id: key, body: 'Keep typing here', images: [], recorded_at: new Date().toISOString() });
      post.release();
      await expect(log.getByRole('article', { name: 'Outgoing message' })).toHaveCount(0);
      await expect(log.getByText('Keep typing here')).toHaveCount(1);
      await stable();
      await expect(message(page)).toHaveValue('Unfinished');
      await jump.click();
      await expect.poll(() => gap(box)).toBeLessThanOrEqual(1);
      await expect(jump).toHaveCount(0);
      await reading.evaluate(el => el.scrollIntoView({ block: 'start' }));
      await page.route('**/api/commands', route => route.fulfill({ status: 413, body: 'Too large' }), { times: 1 });
      await message(page).press('Control+Shift+Enter');
      await expect(pane(page).getByRole('alert')).toHaveText('The operation was rejected. Read the current conversation before trying again.');
      await expect(jump).toHaveCount(0);
      await stable();
    } finally { image.release(); post.release(); await f.closeRouted(page); }
  });

  for (const author of ['commander', 'fixture-codex']) test(`an unknown receipt in a thread started by ${author} offers a same-key retry without clearing later input`, async ({ page }, info) => {
    const f = new Fixture();
    const keys: string[] = [];
    try {
      await f.start();
      const start = (actor: string, body: string) => f.apply(actor, { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' });
      await start('commander', 'Beta plan');
      await f.enroll();
      await start(author, 'Alpha plan');
      await f.connect(page);
      await f.zoom(page);
      await open(page, 'Alpha plan');
      const original = pane(page).locator('.conversation .message').first();
      const position = await y(original);
      const input = await y(message(page));
      const stable = async () => {
        await expect(original).toBeInViewport();
        expect(await y(original)).toBeCloseTo(position, 0);
        expect(await y(message(page))).toBeCloseTo(input, 0);
      };
      await page.route('**/api/commands', route => {
        keys.push(route.request().postDataJSON().key);
        return keys.length > 1 ? route.continue() : route.abort('failed');
      });
      await message(page).fill('Recoverable');
      await send(page).click();
      const log = pane(page).locator('.conversation');
      const status = log.getByRole('status');
      await expect(status.filter({ hasText: unknown })).toBeVisible();
      await expect(log.getByText('Recoverable')).toHaveCount(1);
      // A commander message keeps its own delivery line while the next one is unconfirmed.
      if (author === 'commander') await expect(original.getByLabel('Message delivery', { exact: true })).toBeVisible();
      await message(page).fill('Later draft');
      await stable();
      await shot(page, info, `recovery-${author}`);
      await page.getByRole('button', { name: 'Retry saved submission' }).click();
      await expect(log.getByRole('status')).toHaveCount(0);
      await expect(log.getByText('Recoverable')).toHaveCount(1);
      await expect(message(page)).toHaveValue('Later draft');
      await stable();
      expect(keys).toEqual([keys[0], keys[0]]);
      expect((await f.state()).comments.filter(c => c.body === 'Recoverable')).toHaveLength(1);
    } finally { await f.close(); }
  });

  test('retrying a new post keeps the other conversation and its draft', async ({ page }, info) => {
    const f = await started(page);
    try {
      const sent = await losePostReceipt(page, f);
      await open(page, 'Alpha plan');
      const url = page.url();
      await message(page).fill('Still reading here');
      const original = pane(page).locator('.conversation .message').first();
      const position = await y(original);
      await shot(page, info, 'before-retry');
      await page.getByRole('button', { name: 'Retry saved submission' }).click();
      await expect(send(page)).toBeEnabled();
      await refresh(page);
      await expect(page).toHaveURL(url);
      await expect(original).toContainText('Alpha plan');
      expect(await y(original)).toBeCloseTo(position, 0);
      await expect(message(page)).toHaveValue('Still reading here');
      expect(sent).toEqual([sent[0], sent[0]]);
      expect((await f.state()).comments.filter(c => c.body === 'Lost post')).toHaveLength(1);
      await shot(page, info, 'after-retry');
    } finally { await f.close(); }
  });

  test('clearing recovery does not resume following near the bottom', async ({ page }) => {
    const f = await started(page);
    try {
      const thread = (await f.state()).comments[0].thread;
      for (let i = 0; i < 10; i++) await f.apply('fixture-codex', { operation: 'comment', thread, body: `History ${i}` });
      await losePostReceipt(page, f);
      await open(page, 'Alpha plan');
      await refresh(page);
      const box = pane(page).locator('.pane-body');
      await expect(page.locator('[data-notice="conversation-rest"]')).toHaveCount(0);
      await expect(box.getByText('History 9')).toBeInViewport();
      await box.evaluate(el => el.scrollTop -= 15);
      await expect.poll(() => gap(box)).toBeCloseTo(15, 0);
      const replay = page.waitForResponse('**/api/commands');
      await page.getByRole('button', { name: 'Retry saved submission' }).click();
      expect((await replay).ok()).toBe(true);
      await refresh(page);
      const reading = box.getByText('History 8');
      const position = await y(reading);
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Later reply' });
      await refresh(page);
      await expect(box.getByText('Later reply')).toHaveCount(1);
      expect(await y(reading)).toBeCloseTo(position, 0);
      await expect(pane(page).getByRole('button', { name: /New messages/ })).toBeInViewport();
    } finally { await f.close(); }
  });

  test('a delayed new post and a rejection leave the active conversation in place', async ({ page }) => {
    const f = await started(page);
    const held = gate();
    try {
      const form = await f.fresh(page);
      await page.route('**/api/commands', async route => { await held.wait; await route.continue(); }, { times: 1 });
      await form.getByRole('textbox').fill('Slow post');
      const request = page.waitForRequest('**/api/commands');
      await form.locator('button.send').click();
      await request;
      await open(page, 'Alpha plan');
      await message(page).fill('Still here');
      held.release();
      await expect(send(page)).toBeEnabled();
      await expect(message(page)).toHaveValue('Still here');
      await expect(message(page)).toBeFocused();
      const original = pane(page).locator('.conversation .message').first();
      const position = await y(original);
      await page.route('**/api/commands', route => route.fulfill({ status: 422, json: { error: 'Try again' } }), { times: 1 });
      await send(page).click();
      await expect(pane(page).getByRole('alert')).toHaveText('Try again');
      expect(await y(original)).toBeCloseTo(position, 0);
      await expect(pane(page).getByRole('group', { name: 'Written message' })).toContainText('Still here');
      await send(page).click();
      await expect(pane(page).getByRole('alert')).toHaveCount(0);
      await expect(pane(page).locator('.conversation .message').last()).toContainText('Still here');
      await expect.poll(async () => (await f.state()).comments.filter(c => c.body === 'Still here')).toHaveLength(1);
    } finally { held.release(); await f.close(); }
  });
});

test('switching identity during a batch stops the outgoing queue', async ({ page }) => {
  const f = await started(page);
  const held = gate(), startedRequest = gate();
  const posts: string[] = [];
  const puts: string[] = [];
  try {
    await open(page, 'Alpha plan');
    await message(page).fill('First of two');
    await message(page).press('Control+Enter');
    await expect(pane(page).getByRole('group', { name: 'Written message' })).toBeVisible();
    page.on('request', r => { if (r.url().endsWith('/api/commands')) posts.push(r.postDataJSON().command.body); });
    page.on('request', r => { if (r.method() === 'PUT' && r.url().includes('/api/drafts/')) puts.push(r.postDataJSON().command.body); });
    await page.route('**/api/commands', async route => {
      const response = await route.fetch();
      startedRequest.release();
      await held.wait;
      await route.fulfill({ response });
    }, { times: 1 });
    await message(page).fill('Only the original author may send');
    await send(page).click();
    await startedRequest.wait;
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('button', { name: 'Disconnect' }).click();
    const key = await readFile(join(f.store, 'credentials/fixture-codex.key'), 'utf8');
    await page.getByLabel('Access key', { exact: true }).fill(key.trim());
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(message(page)).toBeVisible();
    held.release();
    await message(page).fill('Another author');
    await expect(send(page)).toBeEnabled();
    await expect(message(page)).toHaveValue('Another author');
    await expect(pane(page).getByText('Only the original author may send')).toHaveCount(0);
    expect(puts).toEqual(['Only the original author may send']);
    expect(posts).toEqual(['First of two']);
  } finally { held.release(); await f.close(); }
});

test('a refused draft returns to the reopened composer before newer text', async ({ page }) => {
  const f = await started(page);
  const hold = gate();
  try {
    await open(page, 'Alpha plan');
    await page.route('**/api/drafts/*', async route => { await hold.wait; await route.fulfill({ status: 503, json: { error: 'Not saved' } }); });
    await message(page).fill('Original');
    await send(page).click();
    await expect(pane(page).locator('.conversation')).toContainText('Original');
    await pane(page).getByLabel('Close conversation').click();
    await open(page, 'Alpha plan');
    await expect(message(page)).toHaveValue('');
    await message(page).fill('Newer');
    hold.release();
    await expect(message(page)).toHaveValue('Original\nNewer');
    await expect(pane(page).getByRole('status')).toContainText('Not saved');
    await expect(pane(page).locator('.conversation').getByText('Original', { exact: true })).toHaveCount(0);
  } finally { hold.release(); await f.close(); }
});

test.describe('touch composer during delivery', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  for (const retry of [false, true]) test(`reading and typing survive a delayed ${retry ? 'retry' : 'send'}`, async ({ page }) => {
    const f = await started(page, ['Alpha plan']);
    const delivery = gate();
    try {
      const thread = (await f.state()).comments[0].thread;
      for (let i = 0; i < 16; i++) await f.apply('fixture-codex', { operation: 'comment', thread, body: `Observation ${i}` });
      await refresh(page);
      await open(page, 'Alpha plan');
      const field = message(page);
      const log = pane(page).locator('.conversation');
      const earlier = log.getByText('Observation 3', { exact: true });
      await page.route('**/api/commands', async route => { await delivery.wait; await route.continue(); });
      if (retry) await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
      await field.tap();
      await field.fill('Confirm the latest observation');
      await send(page).tap();
      await expect(log.getByText('Confirm the latest observation')).toBeInViewport();
      if (retry) {
        await expect(log.getByRole('status')).toHaveText(unknown);
        await page.getByRole('button', { name: 'Retry saved submission' }).tap();
      }
      await expect(log.getByRole('status')).toHaveText(sending);
      await earlier.evaluate(el => el.scrollIntoView({ block: 'start' }));
      const position = () => earlier.evaluate(el => el.getBoundingClientRect().top - el.closest('.pane-body')!.getBoundingClientRect().top);
      const before = await position();
      const keys = page.getByRole('group', { name: 'Virtual keyboard' });
      for (const name of ['h', 'i']) await keys.getByRole('button', { name, exact: true }).tap();
      await expect(field).toHaveValue('hi');
      await field.evaluate((el: HTMLTextAreaElement) => el.setSelectionRange(1, 1));
      delivery.release();
      await expect(log.getByRole('status')).toHaveCount(0);
      await refresh(page);
      await expect(log.getByText('Confirm the latest observation')).toHaveCount(1);
      await expect(field).toBeFocused();
      expect(await field.evaluate((el: HTMLTextAreaElement) => [el.selectionStart, el.selectionEnd])).toEqual([1, 1]);
      await expect(field).toHaveValue('hi');
      expect(await position()).toBe(before);
      await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
      await expect(keys).toBeHidden();
      await expect(earlier).toBeInViewport();
      expect(await position()).toBe(before);
    } finally { delivery.release(); await f.close(); }
  });
});
