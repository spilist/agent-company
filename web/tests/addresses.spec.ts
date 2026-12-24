import { mock } from 'node:test';
import { bySilence } from '../src/silence.ts';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test, expect, type Page, type Response } from '@playwright/test';
import { stood } from './comment-fixture.ts';
import { Fixture } from './workspace-fixture.ts';

test('a board and a conversation each have an address that survives reload, another device, back and a stale board', async ({ browser }) => {
  test.setTimeout(60000);
  const f = new Fixture(); f.commanderLogin = 'commander@fixture.test';
  try {
    await f.start();
    const root = `${f.origin}/agent-company/`;
    const device = async () => (await browser.newContext({ extraHTTPHeaders: { 'Tailscale-User-Login': 'commander@fixture.test', 'X-Forwarded-For': '100.64.0.1' } })).newPage();
    const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const page = await device();
    await page.goto(root);
    if (process.platform !== 'linux') await f.connect(page);
    const thread = await f.say(page, 'Give this conversation an address.');
    await expect(page).toHaveURL(`${root}other/${thread}`);
    await page.reload();
    await expect(pane(page)).toContainText('Give this conversation an address.');
    await expect(page).toHaveURL(`${root}other/${thread}`);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await expect(page).toHaveURL(`${root}other`);
    await page.goBack();
    await expect(pane(page)).toBeVisible();
    await expect(page).toHaveURL(`${root}other/${thread}`);
    await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();
    await expect(pane(page)).toHaveCount(0);
    await expect(page).toHaveURL(root);

    const entries = await page.evaluate(() => history.length);
    const other = (await f.apply('commander', { operation: 'discuss', target: { kind: 'session', id: 'fixture-codex' }, body: 'A conversation on another board.', session: null })).result.thread;
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true }).locator('[data-thread]')).toHaveCount(2);
    expect(await page.evaluate(() => history.length)).toBe(entries);
    const phone = await device();
    await phone.goto(root);
    if (process.platform !== 'linux') await f.connect(phone);
    const before = await phone.evaluate(() => history.length);
    await phone.goto(`${root}other/${other}`);
    await expect(pane(phone)).toContainText('A conversation on another board.');
    await expect(phone).toHaveURL(`${root}other/${other}`);
    expect(await phone.evaluate(() => history.length)).toBe(before + 1);
    await phone.goto(`${root}other`);
    await expect(phone.getByRole('region', { name: 'Everything else zoomed in', exact: true })).toBeInViewport();
    await expect(pane(phone)).toHaveCount(0);
    await expect(phone).toHaveURL(`${root}other`);
    await phone.locator(`[data-thread="${thread}"] .note-content`).click();
    await expect(phone).toHaveURL(`${root}other/${thread}`);
    await phone.goBack();
    await expect(pane(phone)).toHaveCount(0);
    await expect(phone).toHaveURL(`${root}other`);

    for (const address of ['main/no-such-conversation', 'session:nobody']) {
      await phone.goto(root + address);
      await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toBeVisible();
      await expect(phone.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
      await expect(pane(phone)).toHaveCount(0);
    }
    await phone.getByRole('button', { name: 'Go to the boards', exact: true }).click();
    await expect(phone.getByRole('status').filter({ hasText: 'Not found' })).toHaveCount(0);
    await expect(phone).toHaveURL(root);
    await phone.getByRole('region', { name: 'Everything else whiteboard', exact: true }).getByRole('link', { name: 'Everything else', exact: true }).click();
    await expect(phone).toHaveURL(`${root}other`);
    await phone.getByRole('link', { name: 'Company', exact: true }).click();
    await expect(phone).toHaveURL(root);
    await phone.goBack();
    await expect(phone).toHaveURL(`${root}other`);
    const html = { accept: 'text/html' };
    expect((await phone.request.get(`${root}api/nothing`, { headers: html })).status()).toBe(404);
    for (const accept of ['*/*', 'application/json']) expect((await phone.request.get(`${root}other/${thread}`, { headers: { accept } })).status()).toBe(404);
    const version = await phone.request.get(`${root}_app/version.json`, { headers: html });
    expect(version.headers()['content-type']).toContain('json');
    const script = await phone.evaluate(() => performance.getEntriesByType('resource').find(e => e.name.includes('/_app/immutable/') && e.name.endsWith('.js'))!.name);
    const asset = await phone.request.get(script, { headers: { 'accept-encoding': 'gzip' } });
    expect(asset.headers()['content-encoding']).toBe('gzip');
    expect(asset.headers()['cache-control']).toContain('immutable');
    for (const response of [version, await phone.request.get(`${root}api/state`), await phone.request.get(`${root}_app/immutable/missing.js`, { headers: html })]) {
      expect(response.headers()['cache-control']).toBe('no-store');
    }
  } finally { await f.close(); }
});

const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
const answered = (page: Page, view: string, id: string) => page.waitForResponse(async (response: Response) =>
  response.url().endsWith('/api/state') && response.request().headers()['ac-view'] === view && response.status() === 200 && (await response.text()).includes(id));

async function kept() {
  const f = new Fixture(); f.viewWait = '0';
  await f.start();
  // The commander writes and another session reads: a reader's own write is never answered with an older view.
  f.token = readFileSync(join(f.store, 'credentials/fixture-codex.key'), 'utf8').trim();
  const discuss = async (body: string): Promise<string> => (await f.apply('commander', { operation: 'discuss', target: { kind: 'session', id: 'fixture-codex' }, body, session: null })).result.thread;
  return { f, discuss };
}

test('a new conversation opens from its address for a session whose board was kept before it', async ({ page }) => {
  const { f, discuss } = await kept();
  try {
    await f.openAuthenticated(page);
    await f.whole(page);
    await page.goto('about:blank');
    const id = await discuss('Said while nobody looked.');
    await f.openAuthenticated(page, `/agent-company/other/${id}`);
    await expect(pane(page)).toContainText('Said while nobody looked.');
    await expect(page.getByRole('status').filter({ hasText: 'Not found' })).toHaveCount(0);
  } finally { await f.close(); }
});

test('the full board a phone asks for is no older than the first view it shows', async ({ browser }) => {
  const { f, discuss } = await kept();
  const phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    await discuss('Here from the start.');
    await phone.request.get(`${f.origin}/agent-company/api/state`, { headers: { 'AC-View': 'board', Authorization: `Bearer ${f.token}` } });
    const page = await phone.newPage();
    await f.openAuthenticated(page);
    const more = page.getByRole('button', { name: 'Open goals and conversations', exact: true });
    await expect(more).toBeVisible();
    const shown = page.waitForResponse(response => response.request().headers()['ac-view'] === 'first' && response.status() === 200);
    const id = await discuss('Came while the phone was open.');
    await shown;
    const board = page.waitForResponse(response => response.request().headers()['ac-view'] === 'board');
    await more.click();
    expect(await (await board).text()).toContain(id);
  } finally { await phone.close(); await f.close(); }
});

test('Recent of another reader goes straight to the full board', async ({ browser }) => {
  const { f, discuss } = await kept(), phone = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  try {
    const thread = await discuss('Asked of the session.');
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Answered by the session.' });
    const page = await phone.newPage(), scopes: string[] = [];
    page.on('request', request => { if (request.headers()['ac-view'] === 'board') scopes.push(request.headers()['ac-scope'] ?? ''); });
    await f.openAuthenticated(page);
    await page.getByRole('button', { name: 'Recent', exact: true }).tap();
    await expect(page.locator('[data-recent]')).toContainText('Answered by the session.');
    expect(scopes).not.toContain('recent');
  } finally { await phone.close(); await f.close(); }
});

test('a reload may show the kept board and then takes the newer one by itself', async ({ page }) => {
  const { f, discuss } = await kept();
  try {
    await f.openAuthenticated(page);
    await f.whole(page);
    await page.goto('about:blank');
    const id = await discuss('Said before the reload.');
    const first = page.waitForResponse(response => response.request().headers()['ac-view'] === 'board');
    const newer = answered(page, 'board', id);
    await f.openAuthenticated(page);
    expect((await first).headers()['ac-stale']).toBe('1');
    await newer;
    await expect(page.locator(`[data-thread="${id}"]`)).toHaveCount(1);
  } finally { await f.close(); }
});

const handset = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const message = (page: Page) => pane(page).getByRole('textbox', { name: 'Message', exact: true });
const home = (page: Page) => page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true });
const firstView = (page: Page) => page.getByRole('status').filter({ hasText: 'Open goals and conversations' });
async function goals(...names: string[]) {
  const f = new Fixture();
  await f.start();
  const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Make first use work.', session: 'fixture-codex' })).result.thread as string;
  await f.enroll();
  const codex = (command: Record<string, unknown> & { operation: string }) => f.apply('fixture-codex', command);
  const source = (await f.state()).comments[0].source;
  const ask = async (task: string, body: string) => (await codex({ operation: 'question', thread: task, basis: (await f.thread(task)).basis, body, options: ['Friday'], respondent: 'commander', affects: [], supersedes: null })).key as string;
  const made = [];
  for (const name of names) {
    const mission = (await codex({ operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: `${name} works`, intent: 'Own failures.', source, reason: 'Interpret the request' })).result.object as string;
    await f.apply('commander', { operation: 'place_goal', mission, area: 'board', previous: null, reason: 'Short label.', mission_revision: 1, display_title: `${name} works` });
    const task = (await codex({ operation: 'work', thread, basis: (await f.thread(thread)).basis, mission, mission_revision: 1, title: `Observe ${name}`, requirements: 'Retain the failed caller.', consumer: 'fixture-claude', session: 'fixture-codex' })).result.object as string;
    made.push({ mission, task, question: await ask(task, `Which day for ${name}?`), at: `/agent-company/ac/mission:${mission}` });
  }
  return { f, ask, made };
}
async function drew(page: Page, selector: string) {
  await page.evaluate(selector => {
    delete document.body.dataset.drew;
    const observer = new MutationObserver(() => { if (document.querySelector(selector)) { observer.disconnect(); document.body.dataset.drew = 'yes'; } });
    observer.observe(document, { subtree: true, childList: true });
  }, selector);
  return () => page.evaluate(() => document.body.dataset.drew);
}
async function online(page: Page) {
  const read = page.waitForResponse(response => response.url().endsWith('/api/state'));
  await page.context().setOffline(false);
  await read;
  await expect(page.locator('[data-notice="workspace-stale"], [data-notice="workspace-disconnected"]')).toHaveCount(0);
}

for (const [way, line] of [['Home', 'offline'], ['Back', 'held'], ['Home', 'older'], ['Home', 'unread']] as const) test(`${way} on a phone never asks again for a decision it knows is settled while its read is ${line}`, async ({ browser }) => {
  test.setTimeout(90000);
  const { f, ask, made: [alpha, beta, gamma] } = await goals('Alpha', 'Beta', 'Gamma');
  const context = await browser.newContext(handset);
  let release = () => {}; const held = new Promise<void>(resolve => { release = resolve; });
  try {
    const page = await context.newPage(), card = (id: string) => page.locator(`[data-decision="${id}"]`);
    const before = page.waitForResponse(response => response.request().headers()['ac-view'] === 'first' && response.status() === 200);
    await f.openAuthenticated(page);
    const older = await (await before).text();
    await card(alpha.question).getByRole('link', { name: 'Open decision' }).tap();
    await card(alpha.question).getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).tap();
    const asked = pane(page).locator(`[data-decision-target="${alpha.question}"]`);
    const hold = () => page.route('**/api/state', async route => { await held; await route.fallback().catch(() => {}); });
    await expect(asked).toBeVisible();
    if (line === 'unread') await hold();
    const saved = page.waitForResponse('**/api/commands');
    await (await stood(asked.getByRole('button', { name: 'Friday', exact: true }))).tap();
    expect((await saved).ok()).toBe(true);
    if (line !== 'unread') {
      await expect(asked).toContainText('this question is closed');
      await f.apply('commander', { operation: 'answer', thread: beta.task, question: beta.question, basis: (await f.state()).questions.find(q => q.id === beta.question)!.response_basis, body: 'Friday' });
      await expect(page).toHaveTitle('(1) Agent Company');
    }
    if (line === 'offline') await context.setOffline(true);
    if (line === 'held') await hold();
    let old = 0;
    if (line === 'older') await page.route('**/api/state', route => { if (route.request().headers()['ac-view'] !== 'first') return route.fallback(); old++; return route.fulfill({ headers: { 'content-type': 'application/json', 'AC-Stale': '1', ETag: '"older"' }, body: older }); });
    const again = await drew(page, [alpha, ...line === 'unread' ? [] : [beta]].map(goal => `[data-decision="${goal.question}"]`).join());
    if (way === 'Home') await home(page).tap(); else await page.goBack();
    await expect(page).toHaveURL(`${f.origin}/agent-company/`);
    await expect(firstView(page).or(page.locator('[data-notice="workspace-first-read"]')).first()).toBeVisible();
    await expect(card(gamma.question)).toBeVisible();
    if (line === 'older') await expect.poll(() => old, { timeout: 15000 }).toBeGreaterThan(1);
    if (line === 'offline') await expect(page.locator('[data-notice="workspace-stale"]')).toBeVisible();
    expect(await again()).toBeUndefined();
    const late = await ask(gamma.task, 'Which week for Gamma?');
    if (line === 'older') await page.unroute('**/api/state');
    release(); await context.setOffline(false);
    await expect(card(late)).toBeVisible({ timeout: 20000 });
    expect(await again()).toBeUndefined();
  } finally { release(); await context.setOffline(false); await context.close(); await f.close(); }
});

for (const way of ['another goal', 'Back'] as const) test(`writing a reply cancels ${way} still waiting for its read`, async ({ browser }) => {
  test.setTimeout(90000);
  const { f, made: [alpha, beta] } = await goals('Alpha', 'Beta');
  const context = await browser.newContext(handset);
  try {
    const page = await context.newPage(), menu = page.getByRole('button', { name: 'Boards and decisions', exact: true });
    const goal = (name: string) => page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: name }).first();
    if (way === 'Back') { await f.openAuthenticated(page, beta.at); await menu.tap(); await goal('Alpha works').tap(); await page.getByRole('button', { name: /Observe Alpha/ }).first().tap(); await expect(message(page)).toBeVisible(); await page.evaluate(() => history.replaceState(history.state, '', location.href)); }
    else await f.openAuthenticated(page, `${alpha.at}/${alpha.task}`);
    await expect(message(page)).toBeVisible();
    await context.setOffline(true);
    if (way === 'Back') await page.evaluate(() => history.go(-2));
    else { await menu.tap(); await goal('Beta works').tap(); }
    await expect(page.locator('[data-notice="workspace-tap-loading"], [data-notice="workspace-stale"]').first()).toBeVisible();
    if (way !== 'Back') await menu.tap();
    await message(page).tap();
    await page.keyboard.type('Half a ');
    await online(page);
    await page.keyboard.type('reply');
    await page.waitForTimeout(4000);
    await expect(message(page)).toHaveValue('Half a reply');
    await expect(message(page)).toBeFocused();
    await expect(page).toHaveURL(new RegExp(`${alpha.task}$`));
  } finally { await context.setOffline(false); await context.close(); await f.close(); }
});

test('a request written on the first view keeps its place when a decision tapped before it can be read', async ({ browser }) => {
  test.setTimeout(90000);
  const { f, made: [alpha] } = await goals('Alpha');
  const context = await browser.newContext(handset);
  try {
    const page = await context.newPage(), card = page.locator(`[data-decision="${alpha.question}"]`), request = page.getByRole('textbox', { name: 'New request', exact: true });
    await f.openAuthenticated(page);
    await card.getByRole('link', { name: 'Open decision' }).tap();
    await context.setOffline(true);
    await card.getByRole('button', { name: 'Answer in the conversation ↗', exact: true }).tap();
    await request.focus();
    await page.keyboard.type('Half a ');
    await online(page);
    await page.keyboard.type('request');
    await page.waitForTimeout(4000);
    await expect(request).toHaveValue('Half a request');
    await expect(request).toBeFocused();
    await expect(pane(page)).toHaveCount(0);
  } finally { await context.setOffline(false); await context.close(); await f.close(); }
});

test('a request whose receipt comes late does not open over the next one being written', async ({ page }) => {
  const f = new Fixture();
  let release = () => {}; const held = new Promise<void>(resolve => { release = resolve; });
  try {
    await f.start();
    await f.openAuthenticated(page);
    await f.whole(page);
    const request = page.getByRole('textbox', { name: 'New request', exact: true });
    await page.route('**/api/commands', async route => { await held; await route.continue(); });
    await request.fill('First request');
    const sent = page.waitForRequest('**/api/commands');
    await request.locator('xpath=ancestor::form').getByRole('button', { name: 'Send', exact: true }).click();
    await sent;
    await request.click();
    await page.keyboard.type('Second ');
    release();
    await expect.poll(async () => (await f.state()).comments.map(c => c.body)).toContain('First request');
    await page.keyboard.type('request');
    await page.waitForTimeout(1500);
    await expect(request).toHaveValue('Second request');
    await expect(request).toBeFocused();
  } finally { release(); await f.close(); }
});

test('the link above a goal names and addresses the place it opens', async ({ browser }) => {
  test.setTimeout(90000);
  const { f, made: [alpha] } = await goals('Alpha');
  const context = await browser.newContext(handset);
  try {
    for (const [page, name, href] of [[await context.newPage(), 'Company', '/agent-company/'], [await browser.newPage(), 'ac', '/agent-company/ac']] as const) {
      await f.openAuthenticated(page, alpha.at);
      const up = page.getByRole('navigation', { name: 'Breadcrumb', exact: true }).getByRole('link');
      await expect(up).toHaveText(name);
      await expect(up).toHaveAttribute('href', href);
      await up.click();
      await expect(page).toHaveURL(f.origin + href);
      await expect(name === 'ac' ? page.getByRole('heading', { level: 1, name, exact: true }) : firstView(page)).toBeVisible();
      if (name === 'ac') await page.close();
    }
  } finally { await context.close(); await f.close(); }
});

test('a conversation that moved to another goal never opens over a part of that goal as if it were all of it', async ({ browser }) => {
  test.setTimeout(90000);
  const { f, made: [alpha, beta] } = await goals('Alpha', 'Beta');
  const context = await browser.newContext(handset);
  let release = () => {}; const held = new Promise<void>(resolve => { release = resolve; });
  try {
    const main = (await f.state()).comments[0].thread;
    await f.apply('fixture-codex', { operation: 'work', thread: main, basis: (await f.thread(main)).basis, mission: beta.mission, mission_revision: 1, title: 'Second Beta work', requirements: 'Do it.', consumer: 'fixture-claude', session: 'fixture-codex' });
    const page = await context.newPage(), zoom = page.getByRole('region', { name: 'Beta works zoomed in', exact: true });
    await page.route('**/api/state', async route => { if (route.request().headers()['ac-scope'] === `mission:${beta.mission}`) await held; await route.fallback().catch(() => {}); });
    await f.openAuthenticated(page, `${alpha.at}/${beta.task}`);
    await expect(pane(page)).toContainText('Which day for Beta?');
    const part = await drew(page, '.zoom .work, .zoom .canvas');
    await pane(page).getByRole('button', { name: 'Close conversation', exact: true }).tap();
    await expect(page.locator('main.workspace').getByText('Loading this board…')).toBeVisible();
    await expect(page.locator('[data-notice="workspace-tap-loading"]')).toBeVisible();
    expect(await part()).toBeUndefined();
    release();
    for (const title of ['Observe Beta', 'Second Beta work']) await expect(zoom.locator('.work').filter({ hasText: title })).toHaveCount(1);
  } finally { release(); await context.close(); await f.close(); }
});

test('one Back returns from another goal to the conversation it was opened from', async ({ browser }) => {
  test.setTimeout(90000);
  const { f, made: [alpha, beta] } = await goals('Alpha', 'Beta');
  const context = await browser.newContext(handset);
  try {
    await f.apply('commander', { operation: 'answer', thread: alpha.task, question: alpha.question, basis: (await f.state()).questions.find(q => q.id === alpha.question)!.response_basis, body: 'Friday' });
    const page = await context.newPage(), title = page.getByRole('heading', { level: 1, name: 'Beta works', exact: true });
    await f.openAuthenticated(page, `${alpha.at}/${alpha.task}`);
    await expect(message(page)).toBeVisible();
    await page.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await page.getByRole('navigation', { name: 'Whiteboards', exact: true }).getByRole('link').filter({ hasText: 'Beta works' }).first().tap();
    await expect(title).toBeVisible();
    await expect(page).toHaveURL(f.origin + beta.at);
    await page.goBack();
    await expect(pane(page)).toContainText('Which day for Alpha?');
    await expect(page).toHaveURL(`${f.origin}${alpha.at}/${alpha.task}`);
  } finally { await context.close(); await f.close(); }
});

test('a read is lost by its silence alone, and a page in the background counts none', async () => {
  const document = Object.assign(new EventTarget(), { hidden: false });
  Object.defineProperty(globalThis, 'document', { value: document, configurable: true });
  mock.timers.enable({ apis: ['setInterval', 'Date'] });
  const step = async (seconds: number) => { for (let n = 0; n < seconds; n++) { mock.timers.tick(1000); await new Promise(done => setImmediate(done)); } };
  const show = (hidden: boolean) => { document.hidden = hidden; document.dispatchEvent(new Event('visibilitychange')); };
  try {
    const silence = bySilence(), { readable, writable } = new TransformStream<Uint8Array, Uint8Array>(), writer = writable.getWriter();
    const read = silence.json(new Response(readable));
    for (const part of ['{"whole"', ':', '"answer"']) { void writer.write(new TextEncoder().encode(part)); await step(9); }
    show(true); await step(60); show(false);
    await step(9);
    expect(silence.signal.aborted).toBe(false);
    void writer.write(new TextEncoder().encode('}')); void writer.close();
    expect(await read).toEqual({ whole: 'answer' });
    mock.timers.tick(900); document.dispatchEvent(new Event('visibilitychange'));
    await step(9); expect(silence.signal.aborted).toBe(false);
    await step(2); expect(silence.signal.aborted).toBe(true);
    silence.done();
  } finally { mock.timers.reset(); Reflect.deleteProperty(globalThis, 'document'); }
});

const rows = (page: Page) => page.getByRole('region', { name: 'Recent conversations', exact: true });

async function said(f: Fixture, page: Page) {
  await f.start(); await f.connect(page);
  const main = await f.say(page, 'Make first use work.');
  await f.enroll();
  const say = (actor: string, thread: string, body: string) => f.apply(actor, { operation: 'comment', thread, body });
  const talk = async (actor: string, body: string) => (await f.apply(actor, { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
  await say('fixture-codex', main, 'Reading it now.');
  const asked = await talk('fixture-codex', 'A worker opened this.');
  await f.apply('fixture-codex', { operation: 'question', thread: asked, basis: (await f.thread(asked)).basis, body: 'Which day suits you?', options: ['Friday'], respondent: 'commander', affects: [], supersedes: null });
  const question = (await f.state()).questions[0]!;
  await f.apply('commander', { operation: 'answer', thread: asked, question: question.id, basis: question.response_basis, body: 'Friday.' });
  await talk('fixture-codex', 'Nobody answered this one.');
  await f.frame(main, 'A framed name');
  return { main, asked };
}

async function gated(page: Page, building = 0) {
  let release = () => {}; const gate = new Promise<void>(done => { release = done; }), bases: string[] = [];
  await page.route('**/api/state', async route => {
    const headers = route.request().headers();
    if (headers['ac-scope'] === 'recent' && building-- > 0) return route.fulfill({ status: 503, headers: { 'Retry-After': '1' }, json: { building: true, error: 'still building' } });
    if (headers['ac-view'] === 'board' && !headers['ac-scope']) { bases.push(headers['ac-base'] ?? ''); await gate; }
    await route.continue().catch(() => {});
  });
  return { release, bases };
}

test('Recent shows its rows before the rest of the board and they stay as they are', async ({ page, browser }) => {
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    await said(f, page);
    const phone = await context.newPage(), whole = await gated(phone);
    await f.openAuthenticated(phone, '/agent-company/');
    await phone.getByRole('button', { name: 'Recent', exact: true }).tap();
    await expect(rows(phone).locator('[data-recent]')).toHaveCount(2);
    const early = await rows(phone).innerText();
    expect(early).toContain('A framed name'); expect(early).toContain('Decision · Which day suits you?');
    await phone.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('nobody answered');
    await expect(phone.getByText('Loading conversations…')).toBeVisible();
    await expect(phone.getByText('Nothing matches.')).toHaveCount(0);
    await phone.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('');
    await expect.poll(() => whole.bases.at(-1) ?? '').toMatch(/^\w{64}$/);
    await phone.getByRole('button', { name: 'Boards and decisions', exact: true }).tap();
    await expect(rows(phone)).toHaveCount(0);
    await phone.getByRole('button', { name: 'Recent', exact: true }).tap();
    await expect(rows(phone).locator('[data-recent]')).toHaveCount(2);
    await phone.waitForTimeout(500);
    expect(whole.bases).toHaveLength(1);
    const rest = phone.waitForResponse(response => response.url().endsWith('/api/state') && response.request().headers()['ac-base'] === whole.bases[0] && response.status() === 200);
    whole.release();
    expect(Object.keys(await (await rest).json())).toEqual(['change']);
    await phone.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('nobody answered');
    await expect(phone.getByRole('region', { name: 'Matching conversations', exact: true }).getByRole('link')).toHaveCount(1);
    await phone.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('');
    expect(await rows(phone).innerText()).toBe(early);
  } finally { await context.close(); await f.close(); }
});

test('Recent waits for a board still being built, and a conversation opened from it does not wait for the rest', async ({ page, browser }) => {
  const f = new Fixture(), context = await browser.newContext(handset);
  try {
    const { main } = await said(f, page);
    await f.apply('fixture-codex', { operation: 'comment', thread: main, body: 'A long answer. '.repeat(100) + 'Its last words.' });
    const phone = await context.newPage(), whole = await gated(phone, 1);
    await f.openAuthenticated(phone, '/agent-company/');
    await phone.getByRole('button', { name: 'Recent', exact: true }).tap();
    await expect(rows(phone).locator('[data-recent]')).toHaveCount(2);
    expect(whole.bases, 'the full board is not asked for in its place').not.toContain('none');
    await rows(phone).locator(`[data-recent="${main}"] a`).tap();
    const pane = phone.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const kept = async () => { for (const words of ['Reading it now.', 'Its last words.']) await expect(pane).toContainText(words); return pane.locator('[data-entry]').evaluateAll(all => all.map(entry => (entry as HTMLElement).dataset.entry)); };
    const before = await kept();
    const asked = whole.bases.length;
    await phone.waitForResponse(response => !!response.request().headers()['ac-scope']);
    expect(whole.bases, 'nobody sees the rest under an open conversation').toHaveLength(asked);
    await phone.evaluate(() => new MutationObserver(() => { if (document.querySelector('.pane [data-preview]')) document.body.dataset.cut = 'yes'; }).observe(document.body, { subtree: true, childList: true, attributes: true }));
    await phone.getByRole('button', { name: 'Recent', exact: true }).tap();
    const rest = phone.waitForResponse(response => response.request().headers()['ac-view'] === 'board' && !response.request().headers()['ac-scope']);
    whole.release(); await rest;
    await expect(rows(phone).locator('[data-recent]')).toHaveCount(2);
    await phone.getByRole('textbox', { name: 'Find a conversation', exact: true }).fill('nobody answered');
    await expect(phone.getByRole('region', { name: 'Matching conversations', exact: true }).getByRole('link')).toHaveCount(1);
    expect(await kept()).toEqual(before);
    await expect(phone.locator('body'), 'the open conversation is never cut').not.toHaveAttribute('data-cut');
  } finally { await context.close(); await f.close(); }
});

test('a conversation that arrives in parts only gains messages and keeps the line being read', async ({ page, browser }) => {
  const f = new Fixture(), context = await browser.newContext(handset);
  let release = () => {}; const gate = new Promise<void>(done => { release = done; });
  try {
    const { main } = await said(f, page);
    for (let n = 0; n < 30; n++) await f.apply('fixture-codex', { operation: 'comment', thread: main, body: `Part ${n} ${'word '.repeat(8000)}` });
    const phone = await context.newPage();
    await phone.route('**/api/state', async route => { if (route.request().headers()['ac-after']) await gate; await route.continue().catch(() => {}); });
    await phone.addInitScript(() => {
      const log = { first: 0, lost: 0 }, seen = new Set<string>(); Object.assign(window, { log });
      new MutationObserver(() => {
        const now = new Set([...document.querySelectorAll<HTMLElement>('.pane [data-entry]')].map(entry => entry.dataset.entry!));
        log.first ||= now.size; log.lost += seen.difference(now).size; now.forEach(id => seen.add(id));
      }).observe(document, { subtree: true, childList: true });
    });
    await f.openAuthenticated(phone, `/agent-company/other/${main}`);
    const entries = phone.locator('.pane [data-entry]'), box = phone.locator('.pane-body');
    await expect.poll(() => entries.count()).toBeGreaterThan(20); expect(await entries.count()).toBeLessThan(32); await expect(box).toHaveAttribute('aria-busy', 'true');
    await box.evaluate(el => { el.scrollTop -= el.scrollHeight / 12; });
    const line = () => box.evaluate(el => { const { left, top } = el.getBoundingClientRect(), entry = document.elementsFromPoint(left + 100, top + 24).map(at => at.closest<HTMLElement>('[data-entry]')).find(Boolean)!; return [entry.dataset.entry, Math.round(entry.getBoundingClientRect().top)]; });
    const at = await line();
    release();
    await expect(box).toHaveAttribute('aria-busy', 'false', { timeout: 20000 }); await expect(entries).toHaveCount(32);
    expect(await line()).toEqual(at);
    expect(await phone.evaluate(() => (window as unknown as { log: unknown }).log)).toEqual({ first: 8, lost: 0 });
  } finally { release(); await context.close(); await f.close(); }
});
