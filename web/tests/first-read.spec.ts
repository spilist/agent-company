import { test, expect, type Page, type Request } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

const GROUNDS = 'The installer failed twice on a clean phone.\n\nThe last sentence of the grounds is here.';
const BODY = 'Which scope is reserved for this observation?\nThe second line of the question stays readable.\nA third line.\nThe last line of the question body.';

/** Every state read of a page, with the view it asked for and what crossed the wire. */
function record(page: Page) {
  const reads: { view: string; status: number; bytes: number }[] = [];
  page.on('requestfinished', async (request: Request) => {
    if (!request.url().endsWith('/api/state')) return;
    const response = await request.response();
    const sizes = await request.sizes();
    reads.push({ view: request.headers()['ac-view'] ?? 'full', status: response?.status() ?? 0, bytes: sizes.responseBodySize + sizes.responseHeadersSize });
  });
  return reads;
}

async function login(page: Page, f: Fixture, token = f.token) {
  await page.goto(`${f.origin}/agent-company/`);
  await page.getByLabel('Access key', { exact: true }).fill(token);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
}

test('a phone first reads only its decisions and boards, and the rest when it is asked for', async ({ page, browser }, info) => {
  test.setTimeout(120000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Make first use work without my help.');
    await f.enroll(); await f.frame(thread);
    const source = f.show().comments[0].source;
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread, basis: f.thread(thread).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request' });
    await f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goal.result.object, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' });
    const id = (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: BODY, options: ['Installation only', 'Whole first use'], respondent: 'commander', grounds: GROUNDS, affects: [], supersedes: null })).key as string;

    const touch = await phone.newPage();
    const reads = record(touch);
    await login(touch, f);
    const decisions = touch.getByRole('region', { name: 'Decisions waiting for you', exact: true });
    const card = decisions.locator(`[data-decision="${id}"]`);
    await expect(card).toBeVisible();
    await expect(touch.getByRole('status').filter({ hasText: 'Decisions and boards first.' })).toBeVisible();
    // Nothing is drawn as if it were the whole board: no goals, no new request, no conversations.
    for (const name of ['Everything else whiteboard', 'Goals']) await expect(touch.getByRole('region', { name, exact: true })).toHaveCount(0);
    await expect(touch.getByRole('form', { name: 'New request composer', exact: true })).toHaveCount(0);
    await expect(touch).toHaveTitle('(1) Agent Company');
    await touch.screenshot({ path: info.outputPath('first-390x844.png') });

    await card.getByRole('link', { name: 'Read grounds' }).tap();
    await expect(card.getByText('The last line of the question body.')).toBeVisible();
    await expect(card.getByText('The last sentence of the grounds is here.')).toBeVisible();
    await expect(card.getByRole('list', { name: 'Choices' })).toContainText('Whole first use');
    await expect(card.locator('textarea')).toHaveCount(0);
    await touch.screenshot({ path: info.outputPath('first-grounds-390x844.png'), fullPage: true });

    await touch.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    const menu = touch.getByRole('navigation', { name: 'Whiteboards', exact: true });
    await expect(menu.getByRole('link', { name: 'First use works' })).toBeVisible();
    await expect(menu.getByRole('link', { name: 'Everything else' })).toBeVisible();
    await touch.screenshot({ path: info.outputPath('first-menu-390x844.png') });
    // Wait out at least one poll: a poll asks for the first view again and an unchanged one costs only its headers.
    await touch.waitForTimeout(3500);
    await touch.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await expect.poll(() => reads.length).toBeGreaterThan(1);
    expect(reads.every(read => read.view === 'first'), JSON.stringify(reads)).toBe(true);
    expect(reads[0].status).toBe(200);
    const cumulative = reads.reduce((sum, read) => sum + read.bytes, 0);
    info.attachments.push({ name: 'first-reads.json', contentType: 'application/json', body: Buffer.from(JSON.stringify({ reads, cumulative })) });
    expect(cumulative).toBeLessThan(23000);

    // Answering opens the conversation on the full board, at the decision, with the answer form.
    await card.getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).tap();
    const pane = touch.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane.getByRole('button', { name: 'Whole first use', exact: true })).toBeVisible();
    await expect(pane.getByRole('textbox').first()).toBeVisible();
    expect(reads.filter(read => read.view === 'board')).toHaveLength(1);
    expect(reads.at(-1)!.view).toBe('board');

    // A link that names a place reads the full board as before.
    reads.length = 0;
    await touch.goto(`${f.origin}/agent-company/other/${thread}?decision=${id}`);
    await expect(pane.getByRole('button', { name: 'Whole first use', exact: true })).toBeVisible();
    expect(reads.map(read => read.view)).toEqual(['board']);

    // A written draft keeps the full board from the start of the next visit; the first view is never drawn.
    await f.keep('commander', '0f8fad5b-d9cb-469f-a165-70867728950e', 0, { operation: 'comment', thread, body: 'Not sent yet' });
    reads.length = 0;
    await touch.goto(`${f.origin}/agent-company/`);
    await expect(touch.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expect(touch.getByRole('status').filter({ hasText: 'Decisions and boards first.' })).toHaveCount(0);
    expect(reads.map(read => read.view)).toEqual(['first', 'board']);
  } finally { await phone.close(); await f.close(); }
});

test('a first read answered for an earlier key, a widened screen or another identity draws nothing of the other', async ({ browser }) => {
  test.setTimeout(90000);
  const f = new Fixture();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await f.start();
    const page = await phone.newPage();
    await login(page, f);
    await f.whole(page);
    const thread = await f.say(page, 'Make first use work without my help.');
    await f.enroll();
    const id = (await f.apply('fixture-codex', { operation: 'question', thread, basis: f.thread(thread).basis, body: 'Which scope is reserved?', options: ['A', 'B'], respondent: 'commander', affects: [], supersedes: null })).key as string;

    // A first view still on its way when the screen widens is not drawn; the full board is read next.
    const touch = await phone.newPage();
    const reads = record(touch);
    let hold: () => void = () => {};
    const held = new Promise<void>(resolve => { hold = resolve; });
    await touch.route('**/api/state', async route => {
      if (route.request().headers()['ac-view'] === 'first') await held;
      await route.continue();
    });
    await touch.goto(`${f.origin}/agent-company/`);
    await touch.getByLabel('Access key', { exact: true }).fill(f.token);
    await touch.getByRole('button', { name: 'Connect', exact: true }).click();
    await touch.setViewportSize({ width: 1280, height: 800 });
    hold();
    await expect(touch.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expect(touch.getByRole('status').filter({ hasText: 'Decisions and boards first.' })).toHaveCount(0);
    await expect.poll(() => reads.map(read => read.view).slice(0, 2)).toEqual(['first', 'board']);
    await touch.close();

    // A refused key clears the first view; another identity then sees only its own decisions.
    const other = await phone.newPage();
    await login(other, f);
    const card = other.locator(`[data-decision="${id}"]`);
    await expect(card).toBeVisible();
    await other.route('**/api/state', route => route.fulfill({ status: 401, contentType: 'application/json', body: '{"error":"refused"}' }));
    await expect(other.getByLabel('Access key', { exact: true })).toBeVisible();
    await expect(card).toBeHidden();
    await other.unroute('**/api/state');
    const worker = readFileSync(join(f.store, 'credentials/fixture-claude.key'), 'utf8').trim();
    await other.getByLabel('Access key', { exact: true }).fill(worker);
    await other.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(other.getByRole('region', { name: 'Decisions waiting for you', exact: true })).toContainText('No decision is waiting for you.');
    await expect(card).toHaveCount(0);
  } finally { await phone.close(); await f.close(); }
});
