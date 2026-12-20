import { test, expect, type Page, type Route } from '@playwright/test';
import { resolve } from 'node:path';
import type { Frame, Thread, Workspace } from '../src/workspace.ts';
import { serveEmbed } from './workspace-fixture.ts';

const before = '2026-12-06T02:43:06.856Z';
const framed = '2026-12-06T02:43:37.576Z';
const assessed = '2026-12-06T02:43:59.197Z';
const refreshed = '2026-12-06T02:44:00.000Z';

function observation() {
  const basis = { context_revision: 1, coverage: { count: 1, digest: 'unchanged-source', last_message: 'request' }, previous: null, task: null, mission_revision: null };
  const thread: Thread = { id: 'conversation', target: { kind: 'main' }, revision: 1, generation: 1, session: 'owner', route_role: 'main', coverage: basis.coverage, basis, status: { state: 'main_to_resolve', label: 'Main to resolve', needs_me: false, also_needs_me: false }, interpretation: { frame: 'frame', current: true } };
  const frame: Frame = { id: 'frame', thread: thread.id, actor: 'owner', basis: structuredClone(basis), title: 'Assess the result', summary: 'Technical assessment is pending.', next: 'The consumer assesses the report.', attention: 'main', links: [{ kind: 'task', id: 'work' }], evidence: [], recorded_at: framed };
  const data: Workspace = { schema: 'ac.workspace.v3', actor: 'owner', waiting: [], sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [frame], threads: [thread], goals: [{ mission: 'goal', repository: 'ac', title: 'Goal', closed: false, met: 0, dropped: 0, untouched: false, work: [{ task: 'work', repository: 'ac', title: 'Work', judge: 'consumer', phase: 'reported', label: 'Needs consumer assessment', standing: 'Awaiting judgement', undecided: false, conditions: [{ text: 'Work', square: 'unmet' }] }] }], links: [], repositories: [{ slug: 'ac', remote: null, actor: 'upgrade', reason: 'Home', recorded_at: '2026-12-09T00:00:00.000Z', checkout: true, areas: [] }], boards: { no_area: { goals: 1, threads: 1 }, list: [{ key: 'mission:goal', kind: 'goal', repository: 'ac', title: 'Goal', threads: [], goals: [], readings: [] }, { key: 'other', kind: 'other', repository: null, title: 'Everything else', threads: ['conversation'], goals: [], readings: [] }] }, comments: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, delivery: { attempts: [], receivers: [], pending: [] }, wip: { max_open_goals: 5, open_goals: 1, full: false }, retro: { time_kst: '09:00', period_hours: 24, latest: null }, journal: {
    schema: 'ac.journal.v1', store: 'test-only', observed_at: assessed, missions: [{ id: 'goal', revisions: [] }],
    tasks: [{ id: 'work', mission: 'goal', state: { phase: 'reported', revision: 2, generation: 2 }, current_sortie: 'sortie', latest_report: 'report', reference: null, revisions: [], sorties: [], reports: [], assessments: [] }],
  } };
  return { data, thread, frame };
}

test('the board and conversation follow the reported currency of an interpretation, including after reload', async ({ page }) => {
  const { data, thread, frame } = observation();
  const task = data.journal.tasks[0];
  task.revisions.push({ revision: 2, mission_revision: 1, title: 'Inspect the installed caller', requirements: 'Retain the observed result.', consumer: 'consumer', authority: 'Test data only', reason: 'Reproduce linked assessment currency', actor: 'owner', recorded_at: before });
  task.reports.push({ id: 'report', sortie: 'sortie', basis: { mission_revision: 1, revision: 2, generation: 2 }, actor: 'owner', outcome: 'delivered', summary: 'Observed the installed caller.', resume_when: null, evidence: [], recorded_at: before, commit: null });
  data.interpretations.push({ id: 'work-link', kind: 'work', thread: thread.id, object: task.id, actor: 'owner', basis: thread.basis, recorded_at: before });
  const commands: string[] = [];
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    if (path === 'api/state') await route.fulfill({ json: data });
    else if (path === 'api/identity') await route.fulfill({ status: 404 });
    else if (path.startsWith('api/')) { commands.push(path); await route.fulfill({ status: 405 }); }
    else await route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') ? path : 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('read-only-browser-test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const card = page.locator(`article[data-thread="${thread.id}"]`);
  await page.getByRole('region', { name: 'ac repository', exact: true }).getByRole('link', { name: 'ac', exact: true }).click();
  await expect(page.locator('[data-board="mission:goal"] .conditions li [data-square="unmet"]')).toHaveCount(1);
  await page.locator('[data-board="mission:goal"]').getByRole('link', { name: 'Goal', exact: true }).click(); await expect(page.locator('.doing')).toContainText('Awaiting judgement'); await expect(page.locator('.doing')).toContainText('judge consumer'); await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();
  await page.getByRole('region', { name: 'Everything else whiteboard', exact: true }).getByRole('link', { name: 'Everything else', exact: true }).click();
  const pane = page.getByRole('complementary', { name: 'Selected conversation' });
  await card.locator('.note-content').click();
  await expect(pane.getByText('CURRENT INTERPRETATION', { exact: true })).toBeVisible();

  task.state.phase = 'accepted'; Object.assign(data.goals[0]!, { closed: true, met: 1 }); Object.assign(data.goals[0]!.work[0]!, { phase: 'accepted', label: 'Complete', standing: 'Your decision', undecided: true });
  task.assessments.push({ id: 'assessment', report: 'report', basis: { mission_revision: 1, revision: 2, generation: 2 }, consumer: 'consumer', verdict: 'accept', summary: 'Accepted technical result.', evidence: [], recorded_at: assessed });
  thread.interpretation = { frame: frame.id, current: false }; thread.status = { state: 'new_input', label: 'New input to consider', needs_me: false, also_needs_me: false };
  await expect(card.locator('.status')).toHaveText('New input to consider');
  await expect(pane.getByText('EARLIER INTERPRETATION · NEW CONTEXT', { exact: true })).toBeVisible();
  await expect(pane.getByText('CURRENT INTERPRETATION', { exact: true })).toHaveCount(0);
  await expect(card.locator('.next')).toContainText('EARLIER INTERPRETATION');
  await page.reload();
  await card.locator('.note-content').click();
  await expect(pane.getByText('EARLIER INTERPRETATION · NEW CONTEXT', { exact: true })).toBeVisible();
  await expect(pane.getByText(/^Work · Complete/)).toBeVisible();
  await pane.getByText(/^Work · /).click();
  await expect(pane.getByText(/accept · Accepted technical result\./)).toBeVisible();

  data.frames.push({ ...frame, id: 'refreshed', recorded_at: refreshed, summary: 'Technical assessment accepted; human acceptance is separate.', next: 'Wait for a new eligible case.' });
  thread.interpretation = { frame: 'refreshed', current: true };
  await pane.getByRole('button', { name: 'Conversation', exact: true }).click();
  await expect(pane.getByText('CURRENT INTERPRETATION', { exact: true })).toBeVisible();
  await expect(pane.getByText('Technical assessment accepted; human acceptance is separate.', { exact: true })).toBeVisible();
  // With no goal open, the closed goal still waiting on its question reads as closed on Home.
  await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();
  const goals = page.locator('main').getByRole('region', { name: 'Goals', exact: true });
  await expect(goals.locator('.head .count')).toHaveText('0 open · 1 closed awaiting a decision');
  await expect(goals.locator('[data-goal="goal"] [data-closed]')).toHaveText('Closed · awaiting a decision');
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    await page.reload();
    await expect(page.getByRole('button', { name: 'Go to goals', exact: true })).toHaveCount(0);
    await goals.locator('[data-goal="goal"] [data-closed]').scrollIntoViewIfNeeded();
    await expect(goals.locator('[data-goal="goal"] [data-closed]')).toBeInViewport({ ratio: 1 });
  }
  expect(commands).toEqual([]);
});

async function connectOverlord(page: Page, quotas: (route: Route) => Promise<void>, commander = false) {
  const { data } = observation();
  if (commander) data.actor = 'commander';
  data.overlord = 'https://overlord.test';
  data.seat = { enabled: false, skip: [], version: 0, reason: null, machines: [] };
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    if (path === 'api/state') await route.fulfill({ json: data });
    else if (path === 'api/sidebar') await route.fulfill({ json: { hosts: [{ name: 'machine', sessions: [{ pane: '%1', target: 'work:0.0', agent: 'codex', cwd: '/work/project', state: 'idle', pending_questions: 0 }] }] } });
    else if (path === 'api/quotas') await quotas(route);
    else if (path === 'api/identity') await route.fulfill({ status: 404 });
    else if (path.startsWith('api/')) await route.fulfill({ status: 405 });
    else await route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') ? path : 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  return data;
}

const machinesButton = (page: Page) => page.getByRole('button', { name: 'Machines', exact: true });
const machineDialog = (page: Page) => page.locator('#RailPanel');
const machineControl = (page: Page, name: 'Agents' | 'Account limits' | 'Close machines') =>
  machineDialog(page).getByRole('button', { name, exact: true });

test('Machines closes when its last data source disappears and stays closed when it returns', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  let quotaRequests = 0;
  const data = await connectOverlord(page, route => { quotaRequests++; return route.fulfill({ status: 403 }); });
  const { overlord, seat } = data;
  const refresh = () => page.evaluate(() => window.dispatchEvent(new Event('online')));
  const button = machinesButton(page);
  const dialog = machineDialog(page);
  for (const source of ['overlord', 'seat'] as const) {
    await button.click();
    await expect(dialog.locator('.machines')).toBeVisible();
    await expect(dialog).toContainText('Account limits require commander access');
    delete data[source];
    await refresh();
    await expect(dialog.locator(source === 'seat' ? '.machines' : '.tokens')).toBeHidden();
    await expect(dialog).toBeVisible();
    delete data.overlord;
    delete data.seat;
    await refresh();
    await expect(dialog).toBeHidden();
    await expect(button).toHaveCount(0);
    Object.assign(data, { overlord, seat });
    await refresh();
    await expect(button).toHaveAttribute('aria-expanded', 'false');
    await expect(dialog).toBeHidden();
  }
  expect(quotaRequests).toBe(0);
});

test('an identity change closes Machines even when the next actor can still see the surveys', async ({ page }) => {
  let requests = 0;
  const data = await connectOverlord(page, route => {
    requests++;
    return route.fulfill({ json: { updated_at: Date.now(), accounts: [] } });
  }, true);
  const dialog = machineDialog(page);
  await machinesButton(page).click();
  await expect(dialog).toContainText('No account readings');
  data.actor = 'owner';
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(dialog).toBeHidden();
  await machinesButton(page).click();
  await expect(dialog.locator('.machines')).toBeVisible();
  await expect(dialog).toContainText('Account limits require commander access');
  await expect(dialog.locator('.quotas')).toHaveCount(0);
  await expect(dialog.getByText('AC usage & weekly change')).toHaveCount(0);
  expect(requests).toBe(1);
});

test('quota rows keep their own windows and accounts through refresh failure and recovery', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 664 });
  await page.clock.install();
  let fail = false, codex = 86, claude = 42;
  await connectOverlord(page, route => {
    if (fail) return route.fulfill({ status: 500 });
    const now = Date.now();
    const account = (id: string, provider: string, remaining: number) => ({
      id, provider, number: provider === 'codex' ? 1 : null, current: true, updated_at: now, windows: [{ label: '7d', remaining, extra: true }],
    });
    return route.fulfill({ json: {
      updated_at: now,
      accounts: [{ ...account('one', 'codex', codex), windows: [
        { label: '7d', remaining: codex, resets_at: null },
        { label: 'Spark 5h', remaining: 0, resets_at: Math.floor(now / 1000) + 12600 },
        { label: 'Expired', remaining: 0, resets_at: Math.floor(now / 1000) - 60 },
      ] }, { ...account('two', 'claude', claude), source: 'Shared' }],
    } });
  }, true);
  await machinesButton(page).click();
  await machineControl(page, 'Account limits').click();
  const row = (name: string) => page.locator('.quota').filter({ has: page.getByRole('img', { name, exact: true }) });
  const remaining = (name: string, amount: number) => row(name).getByRole('img', { name: `${amount}% remaining`, exact: true });
  const codexRow = row('Codex 1');
  await expect(remaining('Codex 1', 86)).toBeVisible();
  await expect(remaining('Claude Code', 42)).toBeVisible();
  const named = codexRow.locator('.other');
  await expect(named).toHaveCount(1);
  await expect(named).toContainText('Spark 5h');
  await expect(named.getByRole('img', { name: '0% remaining' })).toBeVisible();
  await expect(named.getByText('3h', { exact: true })).toBeVisible();

  fail = true;
  await page.clock.fastForward(601_000);
  await expect(page.locator('.tokens')).toContainText('refresh failed');
  await expect(remaining('Codex 1', 86)).toBeVisible();
  fail = false; codex = 63; claude = 31;
  await page.clock.fastForward(16_000);
  await expect(page.locator('.tokens')).not.toContainText('refresh failed');
  await expect(remaining('Codex 1', 63)).toBeVisible();
  await expect(remaining('Claude Code', 31)).toBeVisible();
});

for (const width of [390, 1280]) {
  test(`one Machines dialog opens only on request, including in Terminals at ${width}px`, async ({ page }, info) => {
    const phone = width === 390;
    await page.setViewportSize({ width, height: phone ? 844 : 800 });
    const data = await connectOverlord(page, route => route.fulfill({ json: { updated_at: Date.now(), accounts: [] } }));
    const button = (name: string) => page.getByRole('button', { name, exact: true });
    const machines = machinesButton(page);
    const dialog = machineDialog(page);
    const closeMachines = machineControl(page, 'Close machines');
    const usage = page.locator('.tokens');
    const panel = page.locator('.machines');
    if (!phone) await button('Collapse the sidebar').click();
    await expect(usage).toBeHidden();
    await expect(panel).toBeHidden();
    await expect(button('Tokens')).toHaveCount(0);
    await expect(machines).toHaveCount(1);
    await expect(machines).toHaveAttribute('aria-haspopup', 'dialog');
    await expect(machines).toHaveAttribute('aria-expanded', 'false');
    await machines.click();
    await expect(dialog.getByRole('heading', { name: 'Machines', level: 1 })).toBeInViewport();
    await expect(closeMachines).toBeInViewport({ ratio: 1 });
    await expect(usage).toContainText('Account limits require commander access');
    await machineControl(page, 'Agents').click();
    const inventory = panel.getByText('No CLI observations yet.');
    await expect(inventory).toBeInViewport();
    await expect(inventory).toContainText('Check the connection to Overlord.');
    await page.screenshot({ path: info.outputPath(`machines-empty-${width}.png`) });

    const local = { host: 'local', local: true, fresh: false, checked_at: null, agents: [] };
    data.seat!.machines = [local, { ...local, host: 'laptop', local: false }];
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    const help = panel.getByRole('button', { name: /About readiness/ });
    await expect(help).toBeVisible({ timeout: 3000 });
    await help.click();
    await expect(panel.getByRole('region', { name: 'About readiness' })).toBeVisible();
    await page.screenshot({ path: info.outputPath(`unchecked-help-${width}.png`) });
    await panel.getByRole('button', { name: 'local No reading' }).click();
    await expect(panel).toContainText('Check the connection to Overlord.');
    await page.screenshot({ path: info.outputPath(`unchecked-local-${width}.png`) });
    const peer = panel.getByRole('button', { name: 'laptop No reading' });
    await peer.click();
    await expect(panel).toContainText('no CLI survey');
    await expect(panel.locator('.meta')).toHaveText('Peer');
    await page.screenshot({ path: info.outputPath(`unchecked-peer-${width}.png`) });

    await closeMachines.click();
    await button(phone ? 'Boards and decisions' : 'Expand the sidebar').click();
    await expect(panel).toBeHidden();
    await expect(usage).toBeHidden();
    await machines.click();
    await expect(usage).toBeVisible();
    await closeMachines.click();
    const terminals = button('Terminals');
    await terminals.click();
    const list = page.getByLabel('Overlord terminals');
    await expect(list).toBeVisible();
    await expect(terminals).toHaveAttribute('aria-pressed', 'true');
    const label = terminals.getByText('Terminals', { exact: true });
    await expect(label).toBeVisible();
    const clearance = await label.evaluate(async el => {
      await document.fonts.ready;
      const button = el.closest('button')!.getBoundingClientRect();
      const text = el.getBoundingClientRect();
      return { left: text.left - button.left, right: button.right - text.right };
    });
    expect(clearance.left).toBeGreaterThanOrEqual(3);
    expect(clearance.right).toBeGreaterThanOrEqual(0);
    await expect(usage).toBeHidden();
    await expect(panel).toBeHidden();
    await machines.click();
    await machineControl(page, 'Agents').click();
    await expect(peer).toBeInViewport();
    await expect(panel).toBeVisible();
    await expect(usage).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(usage).toBeHidden();
    await expect(list).toBeVisible();
    await machines.click();
    await expect(panel).toBeVisible();
    const opened = await dialog.boundingBox();
    await page.setViewportSize({ width: phone ? 1280 : 390, height: 800 });
    await expect(panel).toBeVisible();
    await expect(dialog).toBeInViewport({ ratio: 1 });
    await expect(closeMachines).toBeInViewport({ ratio: 1 });
    const resized = await dialog.boundingBox();
    expect(phone ? resized!.width : opened!.width).toBeGreaterThan(phone ? opened!.width : resized!.width);
    await page.setViewportSize({ width, height: phone ? 844 : 800 });
    await expect(panel).toBeVisible();
    await expect.poll(() => dialog.boundingBox()).toEqual(opened);
  });
}

test('real Overlord pane tree and keyboard work with a board composer on a phone', async ({ browser }, info) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  const now = Date.now();
  const afterHours = (hours: number) => Math.floor(now / 1000) + hours * 3600;
  await connectOverlord(page, route => route.fulfill({ json: {
    updated_at: now,
    accounts: [
      { id: 'muse-offline', provider: 'muse', updated_at: now, windows: [], error: 'usage unavailable' },
      { id: 'first', provider: 'codex', number: 1, updated_at: now - 3600000, windows: [{ label: '7d', remaining: 0, resets_at: afterHours(11.5) }] },
      { id: 'second', provider: 'codex', number: 2, current: true, updated_at: now, windows: [{ label: '7d', remaining: 86, resets_at: afterHours(121) }] },
      { id: 'third', provider: 'claude', current: true, updated_at: now, banked: 2, banked_expiries: [afterHours(121), afterHours(145)],
        windows: [{ label: '5h', remaining: 80, resets_at: afterHours(2) }, { label: '7d', remaining: 64, resets_at: afterHours(121) }] },
    ],
  } }), true);
  const bar = page.locator('.tokens');
  const checkQuotas = async () => {
    await expect(bar).toBeInViewport();
    await expect(bar).toContainText('No reading');
    const stale = bar.locator('.stale').filter({ hasText: 'Stale' });
    await expect(stale).toHaveCount(1);
    await expect(stale).toContainText('Stale');
    await expect(stale.locator('.reset')).toHaveCSS('font-weight', '700');
    await expect(stale.getByRole('img', { name: 'Codex 1' })).toBeVisible();
    await expect(stale.getByRole('img', { name: '0% remaining' })).toBeVisible();
    await expect(bar.getByRole('img', { name: '86% remaining' })).toBeVisible();
    const claude = bar.locator('.quota').filter({ has: page.getByRole('img', { name: 'Claude Code' }) });
    const iconColor = (name: string) => bar.getByRole('img', { name }).evaluate(el => getComputedStyle(el).color);
    expect(await iconColor('Codex 2')).not.toBe(await iconColor('Claude Code'));
    await expect(claude.getByRole('img', { name: '80% remaining' })).toBeVisible();
    await expect(claude.getByRole('img', { name: '64% remaining' })).toBeVisible();
    await expect(claude.locator('.banked')).toHaveText('5d, 6d');
    await expect(bar.locator('.reset')).toHaveText(['11h', '5d', '120m', '5d']);
    expect(await bar.evaluate(el => [el, ...el.querySelectorAll('.quota, .name, .reset, .banked')]
      .filter(cell => cell.scrollWidth > cell.clientWidth).map(cell => cell.textContent))).toEqual([]);
  };
  const machines = machinesButton(page);
  const dialog = machineDialog(page);
  const accountLimits = machineControl(page, 'Account limits');
  const closeMachines = machineControl(page, 'Close machines');
  const composer = page.locator('main .composer').first();
  const decisions = page.getByRole('region', { name: 'Decisions waiting for you' });
  const boardLayout = () => Promise.all([composer.boundingBox(), decisions.boundingBox()]);
  await expect(composer).toBeVisible();
  const before = await boardLayout();
  await machines.tap();
  await accountLimits.tap();
  await checkQuotas();
  await expect(page.locator('[aria-controls="RailPanel"]')).toHaveAttribute('aria-expanded', 'true');
  await expect(dialog).toBeInViewport({ ratio: 1 });
  await expect(closeMachines).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Escape');
  await expect(machines).toHaveAttribute('aria-expanded', 'false');
  expect(await boardLayout()).toEqual(before);
  for (const target of [composer.getByRole('textbox'), decisions.getByText('Decisions', { exact: true })]) {
    await target.tap({ trial: true });
  }
  await page.setViewportSize({ width: 390, height: 480 });
  const stage = page.locator('.stage');
  const positionOfBoard = () => stage.evaluate(el => el.scrollTop);
  await stage.evaluate(el => el.scrollTo(0, 200));
  const scrolled = await positionOfBoard();
  expect(scrolled).toBeGreaterThan(0);
  await machines.tap();
  await accountLimits.tap();
  await expect(bar).toBeInViewport();
  await bar.locator('.banked').tap({ trial: true });
  await closeMachines.tap();
  await expect.poll(positionOfBoard).toBe(scrolled);
  await machines.tap();
  await stage.evaluate(el => el.scrollTo(0, 20));
  await closeMachines.tap();
  await expect.poll(positionOfBoard).toBe(20);
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
  await page.getByRole('button', { name: 'Boards and decisions' }).tap();
  await expect(bar).toBeHidden();
  await page.getByRole('button', { name: 'Boards and decisions' }).tap();
  await expect(bar).toBeHidden();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByLabel('Collapse the sidebar').click();
  await machines.click();
  await accountLimits.click();
  await expect(bar).toBeInViewport();
  await closeMachines.click();
  await page.getByLabel('Expand the sidebar').click();
  await expect(bar).toBeHidden();
  await machines.click();
  await accountLimits.click();
  await checkQuotas();
  await closeMachines.click();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole('button', { name: 'Boards and decisions' }).click();
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(page.getByLabel('Overlord terminals').locator('[data-tree-id="machine|%1"]')).toBeVisible();
  await expect(bar).toBeHidden();
  await machines.tap();
  await accountLimits.tap();
  await checkQuotas();
  await closeMachines.tap();
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(page.getByLabel('Find a conversation')).toBeVisible();
  await expect(page.getByLabel('Overlord terminals')).toBeHidden();
  await page.getByRole('button', { name: 'Boards and decisions' }).click();
  await page.getByRole('region', { name: 'Everything else whiteboard', exact: true }).getByRole('link', { name: 'Everything else', exact: true }).click();
  // The board composer is always open now: no button tap is needed to reach it.
  await page.getByLabel('New post-it', { exact: true }).tap();
  const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
  const form = page.getByRole('form', { name: 'New post-it composer' });
  for (const [width, height] of [[844, 390], [390, 844], [390, 664]]) {
  await page.setViewportSize({ width, height });
  for (const element of [form, keyboard, form.getByLabel('New post-it'), form.getByRole('button', { name: 'Send', exact: true })]) {
    const bounds = await element.boundingBox();
    expect(bounds).not.toBeNull();
    expect(bounds!.x).toBeGreaterThanOrEqual(0);
    expect(bounds!.x + bounds!.width).toBeLessThanOrEqual(width);
    expect(bounds!.y).toBeGreaterThanOrEqual(0);
    expect(bounds!.y + bounds!.height).toBeLessThanOrEqual(height);
  }
  }
  await page.screenshot({ path: info.outputPath('post-it-keyboard-390x664.png') });
  await keyboard.getByRole('button', { name: 'ㅎ', exact: true }).tap();
  await keyboard.getByRole('button', { name: 'ㅏ', exact: true }).click();
  await expect(page.getByLabel('New post-it', { exact: true })).toHaveValue('하');
  await expect(page.getByLabel('Composing')).toHaveCount(0);
  await page.getByRole('button', { name: 'Hide keyboard' }).click();
  const editor = page.getByLabel('New post-it', { exact: true });
  await expect(editor).toHaveValue('하');
  await editor.tap();
  await editor.fill('A👩‍💻');
  await editor.evaluate((node: HTMLTextAreaElement) => { node.setSelectionRange(node.value.length, node.value.length); node.dispatchEvent(new Event('select')); });
  await keyboard.getByRole('button', { name: 'Backspace', exact: true }).click();
  await expect(editor).toHaveValue('A');
  await page.getByRole('button', { name: 'Hide keyboard' }).tap();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator('.note-content').first().click();
  await page.setViewportSize({ width: 844, height: 390 });
  const reader = page.getByLabel('Selected conversation');
  await expect(reader).toBeVisible();
  const conversation = page.url();
  await machines.tap();
  await accountLimits.tap();
  await bar.locator('.banked').tap({ trial: true });
  await expect(dialog).toBeInViewport({ ratio: 1 });
  await expect(closeMachines).toBeInViewport({ ratio: 1 });
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(dialog).toBeInViewport({ ratio: 1 });
  await expect(closeMachines).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Escape');
  await expect(bar).toBeHidden();
  await expect(page).toHaveURL(conversation);
  await expect(reader).toBeInViewport({ ratio: 1 });
  const closeReader = reader.getByRole('button', { name: 'Close conversation' });
  await closeReader.tap({ trial: true });
  await page.setViewportSize({ width: 844, height: 390 });
  const note = page.locator('.note-content').first();
  await note.evaluate(el => el.scrollIntoView({ block: 'center' }));
  const position = await positionOfBoard();
  expect(position).toBeGreaterThan(0);
  await machines.tap();
  await closeMachines.tap();
  await closeReader.tap();
  await expect(bar).toBeHidden();
  await expect(note).toBeFocused();
  await expect(note).toBeInViewport();
  await expect.poll(positionOfBoard).toBe(position);
  expect(await page.evaluate(() => window.scrollY)).toBe(0);
  await page.setViewportSize({ width: 1280, height: 800 });
  await note.click();
  await page.getByLabel('Collapse the sidebar').click();
  await machines.press('Enter');
  await accountLimits.click();
  await expect(bar).toBeInViewport();
  await page.keyboard.press('Escape');
  await expect(page.locator('.tokens')).toBeHidden();
  await expect(machines).toBeFocused();
  await machines.click();
  await machineControl(page, 'Agents').click();
  await expect(page.locator('.machines')).toBeInViewport();
  await page.keyboard.press('Escape');
  await expect(page.locator('.machines')).toBeHidden();
  await expect(page.getByLabel('Selected conversation')).toBeVisible();
  await page.route('**/api/quotas', route => route.fulfill({ status: 403 }));
  await page.reload();
  await machines.click();
  await expect(bar).toContainText('Commander access required');
  await closeMachines.click();
  const from = new URL(page.url());
  await page.getByLabel('Terminals', { exact: true }).click();
  await page.route('https://overlord.test/**', route => route.fulfill({ contentType: 'text/html', body: '<input aria-label="Terminal input">' }));
  await page.locator('[data-tree-id="machine|%1"]').click();
  // The pane opens inside the board; the board's own address stays.
  await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('src', 'https://overlord.test/embed/t/machine/1');
  const terminalInput = page.frameLocator('.terminal-panel iframe').getByLabel('Terminal input');
  await terminalInput.fill('still typing');
  await machines.click();
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(terminalInput).toHaveValue('still typing');
  await expect(page).toHaveURL(from.href);
  await context.close();
});

const terminalPane = (agent: string) => ({ pane: '%1', target: 'work:0.0', agent, cwd: '/work/project', state: 'idle', pending_questions: 0 });
type TerminalHost = { name: string; sessions: unknown[] | null };

async function openTerminals(page: Page, width: number, answer: () => TerminalHost[] | 'abort', observe: () => boolean | 'null' = () => true, first = false) {
  const data = { schema: 'ac.workspace.v3', actor: 'commander', waiting: [], sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [], threads: [], goals: [], links: [], repositories: [], boards: { no_area: { goals: 0, threads: 0 }, list: [] }, comments: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, delivery: { attempts: [], receivers: [], pending: [] }, wip: { max_open_goals: 5, open_goals: 0, full: false }, retro: { time_kst: '09:00', period_hours: 24, latest: null }, journal: { schema: 'ac.journal.v1', store: 'test-only', observed_at: '2026-12-14T00:00:00.000Z', missions: [], tasks: [] }, overlord: 'https://overlord.test' } as unknown as Workspace;
  data.seat = { enabled: true, skip: [], version: 1, reason: null, machines: ['far', 'survey-only'].map(host => ({ host, local: false, checked_at: 1, fresh: true, agents: [{ name: 'opencode', label: 'OpenCode', availability: 'Fit', profile: 'recognized', pickup: 'unobserved', test: null, last: null }] })) };
  // Only the fields of a real first view (workspace.ts Listing), so Terminals cannot lean on the full board there.
  const { actor, overlord, sessions, questions, decisions, threads, goals, boards, repositories, frames, comments, journal: { tasks, missions }, wiki: { publications } } = data;
  const firstView = { view: 'first', written: 0, actor, overlord, sessions, questions, decisions, threads, goals, boards, repositories, frames, comments, journal: { tasks, missions }, wiki: { publications } };
  const asked: string[] = [];
  await page.clock.install();
  await page.setViewportSize({ width, height: 844 });
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    // A phone at the root may keep reading the first view, which answers on a path of its own.
    if (path === 'api/state') { const seen = observe(); await (seen === 'null' ? route.fulfill({ contentType: 'application/json', body: 'null' }) : seen ? route.fulfill({ json: first && route.request().headers()['ac-view'] === 'first' ? firstView : data }) : route.abort('failed')); }
    else if (path === 'api/sidebar') { asked.push(path); const hosts = answer(); await (hosts === 'abort' ? route.abort('aborted') : route.fulfill({ json: { hosts } })); }
    else if (path === 'api/quotas') await route.fulfill({ json: { updated_at: Date.now(), accounts: [] } });
    else if (path.startsWith('api/')) await route.fulfill({ status: 404 });
    else await route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') ? path : 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await showTerminals(page, width);
  return asked;
}

async function showTerminals(page: Page, width: number) {
  if (width < 900) await page.getByRole('button', { name: 'Boards and decisions' }).click();
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
}

const terminalHost = (page: Page, name: string) => page.getByLabel('Overlord terminals').locator('.machine').filter({ has: page.getByRole('button', { name: `Actions for ${name}`, exact: true }) });

test('the terminal list distinguishes empty, unknown and stale hosts', async ({ page }) => {
  const width = 390;
  const hosts: TerminalHost[] = [{ name: 'here', sessions: [terminalPane('codex')] }, { name: 'far', sessions: [terminalPane('claude')] }, { name: 'idle', sessions: [] }, { name: 'asleep', sessions: null }];
  await openTerminals(page, width, () => hosts);
  const list = page.getByLabel('Overlord terminals');
  for (const host of ['here', 'far']) await expect(list.locator(`[data-tree-id="${host}|%1"]`)).toBeVisible();
  await expect(list.locator('.tree-pane.row.stale')).toHaveCount(0);
  await expect(terminalHost(page, 'here')).not.toContainText('unavailable');
  await expect(terminalHost(page, 'far')).toContainText('Ready · OpenCode');
  const missing = terminalHost(page, 'survey-only');
  await expect(missing).toContainText('unavailable');
  expect(await missing.locator('h2').evaluate(h => h.scrollWidth <= h.clientWidth)).toBe(true);
  await expect(terminalHost(page, 'idle')).not.toContainText('unavailable');
  await expect(list.locator('.empty-host .proj')).toHaveText(['no panes']);
  await expect(terminalHost(page, 'asleep')).toContainText('unavailable');
  await expect(list.getByText('New session')).toHaveCount(0);

  // A host that stops answering keeps its panes until it has missed three readings, as in Overlord.
  hosts[1] = { name: 'far', sessions: null };
  for (let misses = 1; misses < 3; misses++) {
    await page.clock.runFor(5000);
    await expect(terminalHost(page, 'far')).not.toContainText('unavailable');
    await expect(list.locator('[data-tree-id="far|%1"]')).not.toHaveClass(/stale/);
  }
  await page.clock.runFor(5000);
  await expect(terminalHost(page, 'far')).toContainText('unavailable');
  await expect(list.locator('[data-tree-id="far|%1"]')).toHaveClass(/stale/);
  await expect(list.locator('[data-tree-id="here|%1"]')).not.toHaveClass(/stale/);
});

test('the same pane number on two hosts opens each host inside the board and returns, with no credential sent', async ({ page }) => {
  await openTerminals(page, 390, () => [{ name: 'here', sessions: [terminalPane('codex')] }, { name: 'far', sessions: [terminalPane('claude')] }]);
  const from = new URL(page.url());
  const asked = await serveEmbed(page, from.origin);
  for (const host of ['far', 'here']) {
    await page.getByLabel('Overlord terminals').locator(`[data-tree-id="${host}|%1"]`).click();
    await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('src', `https://overlord.test/embed/t/${host}/1`);
    await expect(page.frameLocator('.terminal-panel iframe').getByText(`Pane ${host} 1`)).toBeVisible();
    await expect(page.getByRole('region', { name: 'Terminal', exact: true }).getByRole('heading')).toContainText(host);
    await expect(page).toHaveURL(from.href);
    await page.goBack();
    await expect(page.locator('.terminal-panel')).toHaveCount(0);
    await expect(page).toHaveURL(from.href);
    await showTerminals(page, 390);
  }
  const frames = asked.filter(a => a.path.startsWith('/embed/'));
  expect(frames.map(a => a.path)).toEqual(['/embed/t/far/1', '/embed/t/here/1']);
  expect(frames.map(a => a.authorization)).toEqual([undefined, undefined]);
});

test('a cancelled list request shows no outage', async ({ page }) => {
  let cancel = false;
  const asked = await openTerminals(page, 390, () => (cancel ? (cancel = false, 'abort') : [{ name: 'here', sessions: [terminalPane('codex')] }]));
  const list = page.getByLabel('Overlord terminals');
  await expect(list.locator('[data-tree-id="here|%1"]')).toBeVisible();
  // Safari cancels a request in flight when the page starts to leave, as an Open in Overlord link does.
  cancel = true;
  await page.clock.runFor(5000);
  await expect.poll(() => cancel).toBe(false);
  expect(asked).toHaveLength(2);
  await expect(list.locator('[data-tree-id="here|%1"]')).not.toHaveClass(/stale/);
  await expect(terminalHost(page, 'here')).not.toContainText('unavailable');
  await expect(page.getByText('Terminal list unavailable')).toHaveCount(0);
});

test('Terminals asks once per reading whatever the host count, and not at all once closed', async ({ page }) => {
  let read = 0;
  const asked = await openTerminals(page, 1280, () => [{ name: 'a', sessions: [terminalPane('codex')] }, { name: 'b', sessions: [terminalPane('codex')] }, { name: 'c' + ++read, sessions: [] }]);
  await expect(page.getByLabel('Overlord terminals').locator('[data-tree-id="b|%1"]')).toBeVisible();
  for (const host of ['c2', 'c3']) {
    await page.clock.runFor(5000);
    await expect(terminalHost(page, host)).toBeVisible();
  }
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(page.getByLabel('Overlord terminals')).toBeHidden();
  await page.clock.runFor(30_000);
  expect(asked.length).toBe(3);
});

for (const first of [false, true]) test(`a request cancelled by opening a terminal shows no disconnection, while a real outage still does${first ? ' on the first view' : ''}`, async ({ page }) => {
  let lost = 0;
  const views: string[] = [];
  page.on('request', request => { if (request.url().endsWith('/api/state')) views.push(request.headers()['ac-view'] ?? ''); });
  await openTerminals(page, 390, () => [{ name: 'here', sessions: [terminalPane('codex')] }], () => lost-- <= 0, first);
  const banner = page.getByText('Disconnected · showing last observation');
  await expect(page.getByLabel('Overlord terminals').locator('[data-tree-id="here|%1"]')).toBeVisible();
  // Any moment the banner is drawn counts, however briefly.
  await page.evaluate(() => new MutationObserver(() => { if (document.body.textContent?.includes('Disconnected')) document.body.dataset.flashed = 'yes'; }).observe(document.body, { subtree: true, childList: true, characterData: true }));
  // Safari cancels the observation in flight as the terminal starts to load; the next one answers.
  lost = 1;
  await page.clock.runFor(3000);
  await expect.poll(() => lost).toBe(0);
  await page.clock.runFor(3000);
  await expect.poll(() => lost).toBe(-1);
  await expect(page.locator('body')).not.toHaveAttribute('data-flashed', 'yes');
  lost = 2;
  await page.clock.runFor(3000);
  await expect.poll(() => lost).toBe(1);
  await expect(page.locator('body')).not.toHaveAttribute('data-flashed', 'yes');
  await page.clock.runFor(3000);
  // A short disconnect stays quiet; when automatic retries keep failing for long, the banner appears.
  await expect(banner).toHaveCount(0); await expect(page.getByText(/Last updated \d+s ago · reconnecting…/)).toBeVisible(); await expect(page.locator('body')).not.toHaveAttribute('data-flashed', 'yes');
  lost = 10; await page.clock.runFor(15000);
  await expect(banner).toBeVisible();
  expect([...new Set(views)].sort()).toEqual(first ? ['first'] : ['board', 'first']);
});

test('an answer the page cannot read is no network miss and shows at once', async ({ page }) => {
  let broken = false;
  await openTerminals(page, 390, () => [{ name: 'here', sessions: [terminalPane('codex')] }], () => broken ? 'null' : true);
  await expect(page.getByLabel('Overlord terminals').locator('[data-tree-id="here|%1"]')).toBeVisible();
  broken = true;
  await page.clock.runFor(3000);
  await expect(page.getByText('Disconnected · showing last observation')).toBeVisible();
});
function panelFixtureState() {
  const at = '2026-12-18T00:00:00.000Z';
  const source = { session: 'owner', event: 'at', snapshot: 'at' };
  const basis = { context_revision: 1, coverage: { count: 1, digest: 'd', last_message: null }, previous: null, task: null, mission_revision: null };
  const thread = { id: 'main-thread', target: { kind: 'main' }, revision: 1, generation: 0, session: 'owner', route_role: 'main', coverage: basis.coverage, basis, status: { state: 'main', label: 'Main', needs_me: false, also_needs_me: false }, interpretation: null };
  const data = {
    schema: 'ac.workspace.v3', actor: 'commander', waiting: [], sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [], threads: [thread], goals: [], links: [], repositories: [{ slug: 'ac', remote: null, actor: 'upgrade', reason: 'Home', recorded_at: at, checkout: true, areas: [] }], boards: { no_area: { goals: 0, threads: 1 }, list: [{ key: 'other', kind: 'other', repository: null, title: 'Everything else', threads: ['main-thread'], goals: [], readings: [] }] }, comments: [{ sequence: 1, id: 'c1', thread: 'main-thread', actor: 'commander', body: 'Hello', recorded_at: at, source, acknowledged_by: [], images: [], report: null, report_commit: null, mark: 'recent' }], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, delivery: { attempts: [], receivers: [], pending: [] }, wip: { max_open_goals: 5, open_goals: 0, full: false }, retro: { time_kst: '09:00', period_hours: 24, latest: null }, journal: { schema: 'ac.journal.v1', store: 'test-only', observed_at: at, missions: [], tasks: [] }, overlord: 'https://overlord.test', seat: { enabled: true, skip: [], version: 0, reason: null, machines: [{ host: 'local', local: true, fresh: true, checked_at: Date.now(), agents: [] }] },
  };
  return data;
}

async function overlay(page: Page, sources: 'all' | 'local' | 'usage' = 'all') {
  const state = () => {
    const { overlord, seat, ...value } = panelFixtureState();
    return { ...value, overlord: sources === 'all' ? overlord : undefined, seat: sources === 'usage' ? undefined : seat };
  };
  await page.route('**/api/machine-resources*', route => route.fulfill({ status: 503 }));
  await page.route('**/api/usage?hours=*', route => route.fulfill({ json: {
    at: Date.now(), since: Date.now() - 86400000, groups: [], tokens: { value: 0, complete: true },
    role_totals: [], owner_totals: [], devices: [], weekly: [], outcomes: [], coverage: {}, refreshBlocked: false
  } }));
  await page.route('**/api/state', route => route.request().headers()['ac-view'] === 'first' ? route.fulfill({ json: { view: 'first', written: 0, ...state(), decisions: [], questions: [], threads: [], goals: [], sessions: [], frames: [], comments: [], journal: { tasks: [], missions: [] }, wiki: { publications: [] } } }) : route.fulfill({ json: state() }));
  await page.route('**/api/identity', route => route.fulfill({ status: 404 }));
  await page.route('**/api/quotas', route => route.fulfill({ json: { updated_at: Date.now(), accounts: [{ id: 'one', provider: 'codex', updated_at: Date.now(), windows: [{ label: '7d', remaining: 64, resets_at: null }] }] } }));
  await page.route('**/api/sidebar', route => route.fulfill({ json: { hosts: [] } }));
  await page.route('**/*', async route => {
    const url = new URL(route.request().url());
    if (url.hostname === 'overlord.test') return route.fulfill({ body: 'Overlord' });
    const path = url.pathname.slice('/agent-company/'.length);
    if (path.startsWith('api/')) return route.fallback();
    return route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') ? path : 'index.html') });
  });
}

test('Machines opens over Home, Recent, Boards and conversations without resizing the workspace', async ({ browser }) => {
  test.setTimeout(240000);
  for (const [width, height] of [[390, 664], [1280, 800]] as const) {
    const context = await browser.newContext({ viewport: { width, height }, hasTouch: width === 390, isMobile: width === 390 });
    const page = await context.newPage();
    try {
      await overlay(page);
      await page.goto('https://overlay.test/agent-company/');
      await page.getByLabel('Access key', { exact: true }).fill('test-key');
      await page.getByRole('button', { name: 'Connect', exact: true }).click();
      await expect(page.locator('main.workspace')).toBeVisible();
      if (width === 390) await expect(page.getByRole('button', { name: 'Open goals and conversations', exact: true })).toBeVisible();
      const dialog = machineDialog(page);
      const frame = page.locator('.frame');
      const check = async () => {
        const before = await frame.boundingBox();
        const address = page.url();
        await machinesButton(page).click();
        await expect(dialog.locator('.quota')).toBeVisible();
        await expect(dialog).toBeInViewport({ ratio: 1 });
        await expect(dialog).toHaveAccessibleName('Machines');
        expect(await dialog.evaluate(el => el.matches(':modal') && el.contains(document.activeElement))).toBe(true);
        expect(await frame.boundingBox()).toEqual(before);
        const box = await dialog.boundingBox();
        expect(box!.height).toBeGreaterThan(height / 2);
        await page.keyboard.press('Escape');
        await expect(dialog).toBeHidden();
        await expect(page).toHaveURL(address);
        expect(await frame.boundingBox()).toEqual(before);
        return box;
      };
      const home = await check();
      const boards = page.getByRole('button', { name: 'Boards and decisions', exact: true });
      if (width === 390) await boards.click();
      expect(await check()).toEqual(home);
      if (width === 390) await boards.click();
      await expect(dialog).toBeHidden();
      if (width === 390) await boards.click();
      const recent = page.getByRole('button', { name: 'Recent', exact: true });
      await recent.click();
      await expect(page.getByRole('region', { name: 'Recent conversations', exact: true })).toBeVisible();
      expect(await check()).toEqual(home);
      if (width === 390) await recent.click();
      await page.goto('https://overlay.test/agent-company/other/main-thread');
      const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
      await expect(pane).toBeVisible();
      expect(await check()).toEqual(home);
      await expect(pane).toBeVisible();
    } finally { await context.close(); }
  }
});

for (const source of ['local', 'usage'] as const) {
  test(`a commander without Overlord opens ${source === 'local' ? 'local machines' : 'usage alone'} in a 390px conversation`, async ({ browser }, info) => {
    const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const page = await context.newPage();
    try {
      await overlay(page, source);
      await page.goto('https://overlay.test/agent-company/');
      await page.getByLabel('Access key', { exact: true }).fill('test-key');
      await page.getByRole('button', { name: 'Connect', exact: true }).click();
      await expect(page.locator('main.workspace')).toBeVisible();
      await page.goto('https://overlay.test/agent-company/other/main-thread');
      const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
      await expect(pane).toBeVisible();
      await expect(page.getByRole('button', { name: 'Tokens', exact: true })).toHaveCount(0);
      await machinesButton(page).tap();
      const dialog = machineDialog(page);
      await expect(dialog).toBeVisible();
      if (source === 'local') await expect(dialog.locator('.machines')).toBeVisible();
      await dialog.getByText('AC usage & weekly change', { exact: true }).tap();
      await expect(dialog.getByRole('region', { name: 'Usage breakdown' })).toContainText('Local AC sessions only.');
      await page.screenshot({ path: info.outputPath(`panel-390-no-overlord-${source}.png`) });
      await machineControl(page, 'Close machines').tap();
      await expect(pane.getByRole('button', { name: 'Close conversation', exact: true })).toBeVisible();
      await expect(pane.getByRole('link', { name: 'Open the terminal', exact: true })).toHaveCount(0);
    } finally { await context.close(); }
  });
}

test('Escape closes Machines before leaving an open edit and then the conversation', async ({ page }) => {
  await overlay(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('https://overlay.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('test-key');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.goto('https://overlay.test/agent-company/other/main-thread');
  await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('textbox', { name: 'Edit message', exact: true });
  await editor.fill('Changed by mistake');
  await machinesButton(page).click();
  await expect(machineDialog(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(machineDialog(page)).toBeHidden();
  await expect(editor).toBeFocused();
  await expect(editor).toHaveValue('Changed by mistake');
  await page.keyboard.press('Escape');
  await expect(editor).toHaveCount(0);
  const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
  await expect(pane).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(pane).toBeHidden();
});

for (const width of [390, 1280]) {
  test(`three machine surveys survive empty limits, resume and reopen at ${width}px`, async ({ page }, info) => {
    await page.setViewportSize({ width, height: 844 });
    await page.clock.install();
    const checked_at = Date.now();
    let reading = 0;
    const hosts = ['desktop', 'server', 'laptop'];
    const data = await connectOverlord(page, route => {
      const windows = ['5h', '7d', '5h', '7d'].map((label, i) => ({ label, remaining: reading + i, resets_at: Math.floor(checked_at / 1000) + (reading === 30 ? 20 : 600) }));
      const account = (provider: string, id: string) => ({ provider, id, cli: provider === 'google' ? 'agy' : provider, number: id.charCodeAt(0) - 97, current: true, updated_at: checked_at, windows });
      return route.fulfill({ json: {
        updated_at: checked_at,
        surveys: hosts.map(host => ({ host, checked_at, cli: 'pi', fresh: true, quota: { updated_at: checked_at, positive: true } })),
        accounts: reading ? [{ ...account('google', 'a'), source: 'Shared', error: 'Local login required' }, ...['b', 'c', 'd'].map(id => account('codex', id))] : []
      } });
    }, true);
    data.seat!.machines = hosts.map((host, i) => ({
      host, local: !i, fresh: true, checked_at,
      agents: ['pi', 'agy', 'codex', 'claude', 'opencode', 'muse'].map(name => ({
        name, label: name, profile: 'recognized', availability: name === 'pi' ? 'Fit' : 'Quota unknown', pickup: 'off', last: null, test: null
      }))
    }));
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    const machines = machinesButton(page);
    await machines.click();
    const panel = machineDialog(page);
    await expect(panel).toContainText('No account readings');
    await expect(panel.locator('.sample').filter({ hasText: 'OK' })).toHaveCount(3);
    await expect(panel.getByRole('button', { name: /agy, No data/ })).toHaveCount(3);
    reading = 30;
    await page.clock.fastForward(16000);
    const group = panel.locator('.quota').filter({ hasText: 'antigravity' });
    await expect(group.locator('.window')).toHaveCount(4);
    await expect(panel.getByRole('img', { name: 'Codex 3' })).toBeVisible();
    await page.evaluate(() => {
      Object.defineProperty(document, 'hidden', { value: true, configurable: true });
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await page.clock.fastForward(10000);
    let release!: () => void;
    const held = new Promise<void>(done => { release = done; });
    await page.route('**/api/quotas', async route => { await held; await route.fallback(); }, { times: 1 });
    reading = 50;
    await page.evaluate(() => {
      Reflect.deleteProperty(document, 'hidden');
      document.dispatchEvent(new Event('visibilitychange'));
    });
    try {
      // The old window expired while hidden. It must disappear before the held refresh times out.
      await expect(group).toContainText('Reset passed', { timeout: 3000 });
      await expect(group.locator('.window')).toHaveCount(0);
    } finally { release(); }
    await expect(group).toContainText('53%');
    await machineControl(page, 'Close machines').click();
    reading = 70;
    await machines.click();
    await expect(group).toContainText('73%');
    await machineControl(page, 'Agents').click();
    const matrix = panel.getByRole('table', { name: 'Machines and CLIs' });
    for (const name of ['pi', 'agy', 'codex']) {
      const row = matrix.getByRole('row').filter({ has: page.getByRole('rowheader', { name, exact: true }) });
      await expect(row).toBeInViewport({ ratio: 1 });
      if (name !== 'pi') await expect(row).toContainText('70%');
    }
    const summary = matrix.getByRole('rowheader', { name: 'agy', exact: true });
    await expect(summary).toContainText('Shared');
    await expect(summary).toContainText('Local login required');
    await expect(matrix.getByRole('button', { name: /desktop pi,/ })).toHaveAccessibleDescription(/OK/);
    await machineControl(page, 'Account limits').click();
    await expect(group).toBeInViewport();
    await expect(group).toContainText('73%');
    expect(await panel.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await machineControl(page, 'Agents').click();
    await expect(matrix).toBeInViewport();
    await page.screenshot({ path: info.outputPath('three-machines.png') });
    await matrix.getByRole('rowheader', { name: 'codex', exact: true }).getByRole('button').click();
    await expect(panel.locator('.quota[data-agent=codex]').first()).toBeFocused();
    await expect(panel.locator('.quota[data-agent=codex]').first()).toBeInViewport();
    const details = panel.getByRole('region', { name: 'CLI details' });
    const pi = panel.getByRole('button', { name: /desktop pi,/ });
    await pi.click();
    await expect(details.getByText(/Login, model/)).toBeInViewport({ ratio: 1 });
    if (width === 390) await page.setViewportSize({ width, height: 664 });
    const agy = panel.getByRole('button', { name: /desktop agy,/ });
    await agy.focus();
    await page.keyboard.press('Enter');
    await expect(agy).toBeFocused();
    await expect(details.getByText(/No quota reading/)).toBeInViewport({ ratio: 1 });
    await page.keyboard.press('Space');
    await expect(details).toHaveCount(0);
    for (const machine of data.seat!.machines) {
      machine.checked_at = checked_at + 1;
      const agent = machine.agents.find(a => a.name === 'pi')!;
      agent.profile = 'missing';
      agent.availability = 'CLI not found';
    }
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await expect(matrix.getByRole('button', { name: /pi, Missing/ })).toHaveCount(3);
    await expect(matrix.locator('.sample').filter({ hasText: 'OK' })).toHaveCount(0);
  });
}
