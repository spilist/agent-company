import { test, expect, type Page, type Route } from '@playwright/test';
import { resolve } from 'node:path';
import type { Frame, Listing, Thread, Workspace } from '../src/workspace.ts';
import { ATLAS_HOSTS, ATLAS_LIMITS, ATLAS_MACHINES, ATLAS_NOW } from '../src/design-fixtures.ts';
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
  await expect(goals.locator('.top .dim')).toHaveText('0 open, 1 closed');
  await expect(goals.locator('[data-goal="goal"] [data-outcome]')).toHaveText('Closed, a question is open');
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 844 });
    await page.reload();
    await expect(page.getByRole('button', { name: 'Go to goals', exact: true })).toHaveCount(0);
    await goals.locator('[data-goal="goal"] [data-outcome]').scrollIntoViewIfNeeded();
    await expect(goals.locator('[data-goal="goal"] [data-outcome]')).toBeInViewport({ ratio: 1 });
  }
  expect(commands).toEqual([]);
});

async function connectOverlord(page: Page, quotas: (route: Route) => Promise<void>, commander = false, before?: (data: Workspace) => void) {
  const { data } = observation();
  if (commander) data.actor = 'commander';
  data.overlord = 'https://overlord.test';
  data.seat = { enabled: false, skip: [], version: 0, reason: null, machines: [] };
  before?.(data);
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

test('a folded phone panel stays closed when its control disappears and returns', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const data = await connectOverlord(page, route => route.fulfill({ json: { updated_at: Date.now(), accounts: [] } }));
  const button = page.getByRole('button', { name: 'Capacity', exact: true });
  await button.click();
  await expect(page.locator('.rail-row')).toBeVisible();
  const { overlord, seat } = data;
  delete data.overlord;
  delete data.seat;
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(button).toBeHidden();
  await expect(page.locator('.rail-row')).toBeHidden();
  Object.assign(data, { overlord, seat });
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(button).toBeVisible();
  await expect(page.locator('.rail-row')).toBeHidden();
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
  await page.getByRole('button', { name: 'Capacity' }).click();
  const row = (name: string) => page.locator('.quota').filter({ has: page.getByRole('img', { name, exact: true }) });
  const remaining = (name: string, amount: number) => row(name).getByRole('img', { name: `${amount}% remaining`, exact: true });
  const codexRow = row('Codex');
  await expect(remaining('Codex', 86)).toBeVisible();
  await expect(remaining('Claude Code', 42)).toBeVisible();
  const named = codexRow.locator('.other');
  await expect(named).toHaveCount(1);
  await expect(named).toContainText('Spark 5h');
  await expect(named.getByRole('img', { name: '0% remaining' })).toBeVisible();
  await expect(named.getByText('3h', { exact: true })).toBeVisible();

  fail = true;
  await page.clock.fastForward(601_000);
  await expect(page.locator('#RailPanel')).toContainText('Could not refresh the accounts');
  await expect(remaining('Codex', 86)).toBeVisible();
  fail = false; codex = 63; claude = 31;
  await page.clock.fastForward(16_000);
  await expect(page.locator('#RailPanel')).not.toContainText('Could not refresh');
  await expect(remaining('Codex', 63)).toBeVisible();
  await expect(remaining('Claude Code', 31)).toBeVisible();
});

for (const width of [390, 1280]) {
  test(`Capacity opens only on request, including in Terminals at ${width}px`, async ({ page }) => {
    const phone = width === 390;
    await page.setViewportSize({ width, height: phone ? 844 : 800 });
    const data = await connectOverlord(page, route => route.fulfill({ json: { updated_at: Date.now(), accounts: [] } }));
    const button = (name: string) => page.getByRole('button', { name, exact: true });
    const capacity = button('Capacity');
    const panel = page.locator('.capacity');
    if (!phone) await button('Collapse the sidebar').click();
    await expect(panel).toBeHidden();
    await capacity.click();
    await expect(panel).toContainText('No CLI observations yet. Check the connection to Overlord.');

    const local = { host: 'local', local: true, fresh: false, checked_at: null, agents: [] };
    data.seat!.machines = [local, { ...local, host: 'laptop', local: false }];
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    const machine = (host: string) => panel.locator(`[data-machine="${host}"]`);
    await expect(machine('laptop').locator('summary')).toContainText('never checked', { timeout: 3000 });
    await machine('local').locator('summary').click();
    await expect(machine('local')).toContainText('Check the connection to Overlord.');
    await machine('laptop').locator('summary').click();
    await expect(machine('laptop')).toContainText('no CLI survey');

    await button(phone ? 'Boards and decisions' : 'Expand the sidebar').click();
    await expect(panel).toBeHidden();
    await capacity.click();
    await expect(panel).toBeInViewport();
    const terminals = button('Terminals');
    await terminals.click();
    const list = page.getByLabel('Overlord terminals');
    await expect(list).toBeVisible();
    await expect(terminals).toHaveAttribute('aria-pressed', 'true');
    await expect(panel).toBeHidden();
    await capacity.click();
    await expect(panel).toBeInViewport();
    await page.keyboard.press('Escape');
    await expect(panel).toBeHidden();
    await expect(list).toBeVisible();
  });
}

test('real Overlord pane tree and keyboard work with a board composer on a phone', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  const now = Date.now();
  const afterHours = (hours: number) => Math.floor(now / 1000) + hours * 3600;
  await connectOverlord(page, route => route.fulfill({ json: {
    updated_at: now,
    accounts: [
      { id: 'muse-offline', provider: 'muse', updated_at: now, windows: [], error: 'usage unavailable' },
      { id: 'first', provider: 'codex', number: 1, updated_at: now - 3600000, windows: [{ label: '7d', remaining: 0, resets_at: afterHours(11.5) }] },
      { id: 'second', provider: 'codex', number: 2, current: true, updated_at: now, banked: 0, windows: [{ label: '7d', remaining: 86, resets_at: afterHours(121) }] },
      { id: 'third', provider: 'claude', current: true, updated_at: now, banked: 2, banked_expiries: [afterHours(121), afterHours(145)],
        windows: [{ label: '5h', remaining: 80, resets_at: afterHours(2) }, { label: '7d', remaining: 64, resets_at: afterHours(121) }] },
    ],
  } }), true);
  const bar = page.locator('.capacity');
  const checkQuotas = async () => {
    await expect(bar).toBeInViewport();
    await expect(bar.locator('[data-agent=muse]')).toContainText('no reading');
    const old = bar.locator('.quota').filter({ has: page.getByRole('img', { name: 'Codex 1' }) });
    await expect(old).toContainText(/6\dm old/);
    await expect(old.getByRole('img', { name: '0% remaining' })).toBeVisible();
    await expect(bar.getByRole('img', { name: '86% remaining' })).toBeVisible();
    const claude = bar.locator('[data-agent=claude]');
    await expect(claude.getByRole('img', { name: '80% remaining' })).toBeVisible();
    await expect(claude.getByRole('img', { name: '64% remaining' })).toBeVisible();
    await expect(claude).toContainText('2 banked');
    await expect(bar.locator('.quota').filter({ has: page.getByRole('img', { name: 'Codex 2' }) }).locator('.note')).toHaveText('0 banked');
    await expect(old).not.toContainText('banked');
    await expect(bar.locator('.reset')).toHaveText(['11h', '5d', '120m', '5d']);
    expect(await bar.evaluate(el => [el, ...el.querySelectorAll('.quota, .name, .reset, .note')]
      .filter(cell => cell.scrollWidth > cell.clientWidth).map(cell => cell.textContent))).toEqual([]);
  };
  const usage = page.getByRole('button', { name: 'Capacity' });
  await usage.tap();
  await checkQuotas();
  await expect(usage).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('Escape');
  await expect(usage).toHaveAttribute('aria-expanded', 'false');
  await usage.tap();
  await page.getByRole('button', { name: 'Boards and decisions' }).tap();
  await expect(bar).toBeHidden();
  await page.getByRole('button', { name: 'Boards and decisions' }).tap();
  await expect(page.locator('.capacity')).toBeHidden();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByLabel('Collapse the sidebar').click();
  await usage.click();
  await expect(page.locator('.capacity')).toBeInViewport();
  await page.getByLabel('Expand the sidebar').click();
  await expect(bar).toBeHidden();
  await usage.click();
  await checkQuotas();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole('button', { name: 'Boards and decisions' }).click();
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(page.getByLabel('Overlord terminals').locator('[data-tree-id="machine|%1"]')).toBeVisible();
  await expect(bar).toBeHidden();
  await usage.tap();
  await checkQuotas();
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(page.getByLabel('Find a conversation')).toBeVisible();
  await expect(page.getByLabel('Overlord terminals')).toBeHidden();
  await page.getByRole('button', { name: 'Boards and decisions' }).click();
  await page.getByRole('region', { name: 'Everything else whiteboard', exact: true }).getByRole('link', { name: 'Everything else', exact: true }).click();
  // The board composer is always open now: no button tap is needed to reach it.
  await page.getByLabel('New post-it', { exact: true }).tap();
  const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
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
  const note = page.locator('.note-content').first();
  await page.setViewportSize({ width: 1280, height: 800 });
  await note.click();
  await page.getByLabel('Collapse the sidebar').click();
  await usage.press('Enter');
  await expect(bar).toBeInViewport();
  await page.keyboard.press('Escape');
  await expect(page.locator('.capacity')).toBeHidden();
  await expect(usage).toBeFocused();
  await expect(page.getByLabel('Selected conversation')).toBeVisible();
  await usage.click();
  await expect(bar).toBeInViewport();
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  await expect(bar).toBeHidden();
  await expect(note).toBeFocused();
  await page.route('**/api/quotas', route => route.fulfill({ status: 403 }));
  await page.reload();
  await usage.click();
  await expect(page.locator('#RailPanel')).toContainText('Commander access required');
  const from = new URL(page.url());
  await page.getByLabel('Terminals', { exact: true }).click();
  await page.route('https://overlord.test/**', route => route.fulfill({ body: 'Terminal' }));
  await page.locator('[data-tree-id="machine|%1"]').click();
  // The pane opens inside the board; the board's own address stays.
  await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('src', 'https://overlord.test/embed/t/machine/1');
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

test('a cancelled list request shows no outage, and the list is read on until it closes', async ({ page }) => {
  let cancel = false, read = 0;
  const asked = await openTerminals(page, 390, () => (cancel ? (cancel = false, 'abort') : [{ name: 'here', sessions: [terminalPane('codex')] }, { name: 'b', sessions: [terminalPane('codex')] }, { name: 'c' + ++read, sessions: [] }]));
  const list = page.getByLabel('Overlord terminals');
  await expect(list.locator('[data-tree-id="here|%1"]')).toBeVisible();
  await expect(list.locator('[data-tree-id="b|%1"]')).toBeVisible();
  // Safari cancels a request in flight when the page starts to leave, as an Open in Overlord link does.
  cancel = true;
  await page.clock.runFor(5000);
  await expect.poll(() => cancel).toBe(false);
  expect(asked).toHaveLength(2);
  await expect(list.locator('[data-tree-id="here|%1"]')).not.toHaveClass(/stale/);
  await expect(terminalHost(page, 'here')).not.toContainText('unavailable');
  await expect(page.getByText('Terminal list unavailable')).toHaveCount(0);
  for (const host of ['c2', 'c3']) {
    await page.clock.runFor(5000);
    await expect(terminalHost(page, host)).toBeVisible();
  }
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(list).toBeHidden();
  await page.clock.runFor(30_000);
  expect(asked).toHaveLength(4);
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

async function overlay(page: Page, over = true) {
  const state = () => {
    const value = panelFixtureState();
    if (!over) delete (value as { overlord?: string }).overlord;
    return value;
  };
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

test('a commander without Overlord opens the sidebar Capacity panel in a 390px conversation', async ({ browser }, info) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  try {
    await overlay(page, false);
    await page.goto('https://overlay.test/agent-company/');
    await page.getByLabel('Access key', { exact: true }).fill('test-key');
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.locator('main.workspace')).toBeVisible();
    await page.goto('https://overlay.test/agent-company/other/main-thread');
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await expect(pane).toBeVisible();
    await page.getByRole('button', { name: 'Capacity', exact: true }).click();
    const panel = page.locator('.rail-panel');
    await expect(panel).toBeVisible();
    const shape = await panel.evaluate(el => { const s = getComputedStyle(el); return { position: s.position, overlaying: el.matches(':popover-open'), dialogs: document.querySelectorAll('[role=dialog]').length }; });
    expect(shape.position === 'fixed' || shape.position === 'absolute').toBe(false);
    expect(shape.overlaying).toBe(false);
    expect(shape.dialogs).toBe(0);
    await expect(page.locator('.owner').getByRole('button', { name: 'Close conversation', exact: true })).toBeVisible();
    await expect(page.locator('.owner').getByRole('link', { name: 'Open the terminal', exact: true })).toHaveCount(0);
    await page.screenshot({ path: info.outputPath('panel-390-no-overlord-capacity.png') });
  } finally { await context.close(); }
});

test('Escape leaves an open edit before closing the open Capacity panel', async ({ page }) => {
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
  await page.getByRole('button', { name: 'Capacity', exact: true }).click();
  await expect(page.locator('.rail-panel')).toBeVisible();
  await editor.press('Escape');
  await expect(editor).toHaveCount(0);
  await expect(page.locator('.rail-panel')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.locator('.rail-panel')).toBeHidden();
  await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
});

test('an account keeps its passed reset apart from a fresh reading after the page returns', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const at = Date.now();
  await page.clock.install({ time: at });
  await page.clock.pauseAt(at + 1000);
  let remaining = 30;
  await connectOverlord(page, route => route.fulfill({ json: { updated_at: at, accounts: ['b', 'c'].map((id, i) => ({
    provider: 'codex', id, number: i + 1, current: true, updated_at: Date.now(),
    windows: [{ label: '5h', remaining: i ? remaining + i : remaining === 50 ? 0.4 : remaining, resets_at: Math.floor(at / 1000) + (remaining === 30 ? 20 : 6000) }],
  })) } }), true);
  await page.getByRole('button', { name: 'Capacity', exact: true }).click();
  const rows = page.locator('.quota');
  await expect(rows).toHaveCount(2);
  await expect(rows.first()).toContainText('30%');
  const hide = (hidden: boolean) => page.evaluate(value => { Object.defineProperty(document, 'hidden', { value, configurable: true }); document.dispatchEvent(new Event('visibilitychange')); }, hidden);
  await hide(true);
  await page.clock.fastForward(30000);
  let release!: () => void;
  const held = new Promise<void>(done => { release = done; });
  await page.route('**/api/quotas', async route => { await held; await route.fallback(); }, { times: 1 });
  remaining = 50;
  await hide(false);
  await expect(rows.first()).toContainText('no reading');
  await expect(rows.first()).not.toContainText('30%');
  release();
  await expect(rows.first()).toContainText('<1%');
  await expect(rows.last()).toContainText('51%');
});

test('a recent reading that failed or is unverified says so until it recovers', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  let now = Date.now();
  await page.clock.install({ time: now });
  const forward = (ms: number) => { now += ms; return page.clock.fastForward(ms); };
  let current = false, error: string | null = 'Local collection failed', down = false;
  await connectOverlord(page, route => {
    if (down) return route.fulfill({ status: 503 });
    const at = (seconds: number) => Math.floor(now / 1000) + seconds;
    return route.fulfill({ json: { updated_at: now, accounts: [{ id: 'one', provider: 'codex', number: 1, current, error, updated_at: now,
      windows: [{ label: '5h', remaining: 12, resets_at: at(-60) }, { label: '7d', remaining: 86, resets_at: at(360_000) }] },
    { id: 'two', provider: 'claude', current, error, updated_at: now, windows: [{ label: '7d', remaining: 42, resets_at: at(360_000) }] }] } });
  }, true);
  await page.getByRole('button', { name: 'Capacity', exact: true }).click();
  const codex = page.locator('.quota[data-agent=codex]'), claude = page.locator('.quota[data-agent=claude]');
  await expect(claude.getByRole('img', { name: '42% remaining' })).toBeVisible();
  for (const row of [codex, claude]) await expect(row.locator('.note')).toHaveText('last reading failed');
  expect(await page.locator('.capacity').evaluate(el => [el, ...el.querySelectorAll('.quota, .note')].filter(cell => cell.scrollWidth > cell.clientWidth).length)).toBe(0);

  down = true;
  await forward(601_000);
  await expect(page.locator('#RailPanel')).toContainText('Could not refresh the accounts');
  await expect(claude.locator('.note')).toHaveText('last reading failed');

  down = false; error = null;
  await forward(16_000);
  for (const row of [codex, claude]) await expect(row.locator('.note')).toHaveText('unverified');

  current = true; error = 'Shared collection failed';
  await forward(601_000);
  await expect(claude.locator('.note')).toHaveText('');
  await expect(codex.locator('.note')).not.toContainText(/failed|unverified/);
});

test('running work, load and unreachable machines are told apart', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const at = Date.now();
  const facts = (load_per_mille: number) => ({ observed_at: at, fresh: true, mobility: 'fixed', power: null, charging: null, intent: 'absent', server: null, load_per_mille }) as const;
  const agents = [{ name: 'codex', label: 'Codex', profile: 'recognized', availability: 'Fit', pickup: 'off', last: null, test: null }] satisfies NonNullable<NonNullable<Workspace['seat']>['machines']>[number]['agents'];
  const data = await connectOverlord(page, route => route.fulfill({ json: { updated_at: at, accounts: [] } }), true, data => {
    data.home = { promises: [], goals: [], blocked: [], stalled: { main_missing: false, wip_full: false, wip_open: 0, wip_limit: 5, conditions_attention: 0, conditions_unknown: 0, conditions_board: null }, machines: ['machine · Codex idle · available', 'hot · overloaded · Codex idle · available', 'gone', '1 running task has no recorded machine'] };
    data.seat!.machines = [
      { host: 'machine', local: true, fresh: true, checked_at: at, facts: facts(430), agents: structuredClone(agents) },
      { host: 'hot', local: false, fresh: true, checked_at: at, facts: facts(3200), agents: structuredClone(agents) },
      { host: 'gone', local: false, fresh: false, checked_at: at - 4 * 86_400_000, facts: { ...facts(100), fresh: false }, agents: structuredClone(agents) },
    ];
  });
  const pane = (n: number, agent: string, state: string) => ({ pane: `%${n}`, target: `w:${n}.0`, agent, cwd: '/work', state, pending_questions: 0 });
  await page.route('**/api/sidebar', route => route.fulfill({ json: { hosts: [
    { name: 'machine', sessions: [pane(1, 'codex', 'working'), pane(2, 'claude', 'working'), pane(3, 'codex', 'needs_you'), { ...pane(5, 'codex', 'working'), pending_questions: 1 }, pane(4, 'shell', 'working')] },
    { name: 'hot', sessions: [] }, { name: 'gone', sessions: null },
  ] } }));
  await page.getByRole('button', { name: 'Capacity', exact: true }).click();
  const row = (host: string) => page.locator(`[data-machine="${host}"] summary`);
  await expect(page.locator('.verdict')).toHaveText('Automatic starts are off in Settings');
  await expect(row('machine')).toContainText('2 working');
  await expect(row('machine')).toContainText('2 waiting for you');
  await expect(row('machine').getByRole('img', { name: 'CPU load 43%' })).toBeVisible();
  await expect(row('machine').locator('.start').getByRole('img', { name: 'Codex' })).toBeVisible();
  await expect(row('hot')).toContainText('No agents');
  await expect(row('hot')).toContainText('Overloaded, so nothing starts by itself');
  await expect(row('gone')).toHaveText(/gone\s*Unavailable · last checked 4d ago/);
  await expect(row('gone').getByRole('img')).toHaveCount(0);
  await expect(page.locator('.inventory > .warn')).toHaveText(['1 running task has no recorded machine']);
  await expect(page.locator('.inventory > .warn')).toBeVisible();

  data.seat!.enabled = true;
  data.seat!.reason = 'overloaded (at 2026-12-24 00:00:00 UTC)';
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(row('machine')).toContainText('Overloaded, so nothing starts by itself');
  data.seat!.reason = null;
  for (const m of data.seat!.machines!) m.agents[0]!.availability = 'Skipped';
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(page.locator('.verdict')).toHaveText('Nothing can start automatically: every CLI is skipped in Settings');
  await expect(page.locator('.start')).toHaveCount(0);
  await expect(page.locator('.capacity').getByText('skipped in Settings').filter({ visible: true })).toHaveCount(1);
});

function piCreditState(at = Date.now(), mutate?: (data: any) => void) {
  const data: any = {
    schema: 'ac.workspace.v3', actor: 'commander', overlord: 'https://overlord.test',
    waiting: [], sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [], threads: [], goals: [], links: [], repositories: [],
    boards: { no_area: { goals: 0, threads: 0 }, list: [] }, comments: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] },
    delivery: { attempts: [], receivers: [], pending: [] }, wip: { max_open_goals: 5, open_goals: 0, full: false }, retro: { time_kst: '09:00', period_hours: 24, latest: null },
    journal: { schema: 'ac.journal.v1', store: 'test-only', observed_at: '2026-12-20T00:00:00.000Z', missions: [], tasks: [] },
  };
  const route = { profile: 'pi', provider: 'opengateway', readable: false, listed: true };
  const agent = (name: string) => name === 'pi'
    ? { name: 'pi', label: 'Pi', profile: 'recognized', route, availability: 'Fit', pickup: 'off', last: null, test: null }
    : { name: 'codex', label: 'Codex', profile: 'recognized', route: null, availability: 'Fit', pickup: 'off', last: null, test: null };
  const machine = (host: string, local: boolean) => ({
    host, local, checked_at: at, fresh: true, facts: null, agents: [agent('pi'), agent('codex')],
  });
  data.seat = { enabled: false, skip: [], version: 0, reason: null, machines: [machine('local', true), machine('laptop', false), machine('server', false)] };
  mutate?.(data);
  return { data: data as unknown as Listing, at };
}

function piCredit(at: number, overrides: Record<string, unknown> = {}) {
  return {
    observed_at: at, error: null, fresh: true,
    snapshot: {
      currency: 'USD', balance_micros: 12_340_000, credit_limit_micros: 0, available_balance_micros: 12_340_000,
      model_credits: [{ remaining_micros: 5_000_000, expires_at: at + 86_400_000 }],
      key_status: 'active', suspension_reason: null,
      spending_limit: {
        enforcement: 'hard',
        daily: { limit_micros: 1_500_000, spent_micros: 250_000, remaining_micros: 1_250_000, resets_at: at + 86_400_000 },
        weekly: null,
        monthly: { limit_micros: 50_000_000, spent_micros: 10_200_000, remaining_micros: 39_800_000, resets_at: at + 30 * 86_400_000 },
        as_of: at - 30_000,
      },
      ...overrides,
    },
  };
}

async function connectPiCredits(page: Page, quotas: (route: Route) => Promise<void>, checked = Date.now(), mutate?: (data: any) => void) {
  const { data } = piCreditState(checked, mutate);
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    if (path === 'api/state') await route.fulfill({ json: data });
    else if (path === 'api/quotas') await quotas(route);
    else if (path === 'api/identity') await route.fulfill({ status: 404 });
    else if (path.startsWith('api/')) await route.fulfill({ status: 405 });
    else await route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') || path === 'theme-init.js' ? path : 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  return data;
}

async function openCapacity(page: Page) {
  await page.getByRole('button', { name: 'Capacity', exact: true }).click();
  return {
    pi: page.locator('.quota[data-agent=pi]'),
    exact: page.locator('.exact'),
    start: (host: string) => page.locator(`[data-machine="${host}"] .start`),
  };
}

test('Pi shows one rounded credit, with exact readings per machine on demand and no sum', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 664 });
  const at = Date.now();
  const reading = (host: string, age: number, balance: number, available: number, overrides = {}) => ({
    host, cli: 'pi', checked_at: at, ...piCredit(at - age, { balance_micros: balance, available_balance_micros: available, model_credits: [], spending_limit: null, ...overrides }),
  });
  await connectPiCredits(page, route => route.fulfill({ json: {
    updated_at: at, accounts: [], credits: [
      reading('local', 2000, 2_000_000, 0, { key_status: 'suspended', suspension_reason: 'insufficient_balance' }),
      { host: 'laptop', cli: 'pi', checked_at: at, ...piCredit(at - 1000) }, reading('server', 0, 99_000_000, 99_000_000),
    ],
  } }), at, d => { d.seat.machines[2].agents[0].availability = 'Skipped'; });
  const { pi, exact, start } = await openCapacity(page);
  await expect(pi).toContainText('$12 credit · laptop');
  await expect(pi.locator('.warn')).toHaveText('1 to check');
  await expect(start('local')).toContainText('suspended');
  await expect(start('server')).toContainText('skipped in Settings');
  await exact.locator('summary').click();
  await expect(exact).toContainText('Balance $2.000000 · Credit line $0.000000 · Available $0.000000 · Key suspended, insufficient_balance');
  await expect(exact).toContainText('Balance $12.340000');
  await expect(exact).toContainText('Model credit $5.000000 expires');
  await expect(exact).toContainText('Daily hard limit: $0.250000 spent of $1.500000 · $1.250000 remaining');
  await expect(exact).toContainText('Balance $99.000000');
  await expect(page.locator('#RailPanel')).not.toContainText('$113');
  expect(await page.locator('#RailPanel').evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
});

test('an exhausted hard spending window blocks Pi, unlike a soft or reset one', async ({ page }) => {
  const at = Date.now();
  const spent = (resets: number) => ({ limit_micros: 1_500_000, spent_micros: 1_500_000, remaining_micros: 0, resets_at: resets });
  const reading = (host: string, enforcement: string, resets: number) => ({
    host, cli: 'pi', checked_at: at, ...piCredit(at, {
      model_credits: [], spending_limit: { enforcement, daily: spent(resets), weekly: null, monthly: null, as_of: at - 30_000 },
    }),
  });
  await connectPiCredits(page, route => route.fulfill({ json: {
    updated_at: at, accounts: [], credits: [reading('local', 'hard', at + 3_600_000), reading('laptop', 'soft', at + 3_600_000), reading('server', 'hard', at - 60_000)],
  } }), at);
  const { pi, start } = await openCapacity(page);
  await expect(pi).toContainText('$12 limit exhausted');
  await expect(start('local')).toContainText('limit exhausted');
  for (const host of ['laptop', 'server']) {
    await expect(start(host).getByRole('img', { name: 'Pi', exact: true })).toBeVisible();
    await expect(start(host)).not.toContainText('limit exhausted');
  }
});

test('Pi credit follows its survey, a failed check and a failed refresh, and recovers', async ({ page }) => {
  await page.clock.install();
  const at = Date.now();
  let answer: 'error' | 'credit' | 'down' = 'error', checked = at;
  const data = await connectPiCredits(page, route => answer === 'down' ? route.fulfill({ status: 503 }) : route.fulfill({ json: {
    updated_at: at, accounts: [], credits: [{ host: 'local', cli: 'pi', checked_at: checked,
      ...(answer === 'error' ? { observed_at: at, fresh: true, error: 'invalid', snapshot: null }
        : piCredit(at, { balance_micros: 0, available_balance_micros: 0, model_credits: [{ remaining_micros: 5_000_000, expires_at: at + 60_000 }], spending_limit: null })) }],
  } }), at);
  const { pi, exact, start } = await openCapacity(page);
  await expect(pi).toContainText('no reading');
  await expect(start('local')).toContainText('invalid response');
  answer = 'credit';
  await page.clock.fastForward(16_000);
  await expect(pi).toHaveText(/\$0\.00\s+credit/);
  await expect(start('local')).not.toContainText('invalid response');
  answer = 'down';
  await page.clock.fastForward(16_000);
  await expect(pi).toContainText('old');
  answer = 'credit';
  await page.clock.fastForward(40_000);
  await expect(pi).not.toContainText('old');
  await expect(pi).toContainText('no credit');
  await expect(start('local')).toContainText('no credit');
  await exact.locator('summary').click();
  await expect(exact).toContainText('(expired)');
  data.seat!.machines![0]!.checked_at = at + 1;
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(start('local')).toContainText('credit unknown');
  await expect(pi).toContainText('old');
  checked++;
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await expect(start('local')).toContainText('no credit');
});

test('running, failed and unknown agents are never idle, and an expired survey keeps the work in sight', async ({ page }) => {
  const at = Date.now();
  const machine = (host: string, fresh: boolean) => ({ host, local: false, fresh, checked_at: fresh ? at : at - 86_400_000, agents: [] });
  await connectOverlord(page, route => route.fulfill({ json: { updated_at: at, accounts: [] } }), true, data => {
    data.seat!.machines = [machine('mixed', true), machine('expired', false), machine('silent', true)];
  });
  const pane = (n: number, state: string) => ({ pane: `%${n}`, target: `w:${n}.0`, agent: 'codex', cwd: '/work', state, pending_questions: 0 });
  let down = false;
  await page.route('**/api/sidebar', route => down ? route.fulfill({ status: 503 }) : route.fulfill({ json: { hosts: [
    { name: 'mixed', sessions: [pane(1, 'running'), pane(2, 'error'), pane(3, 'idle')] },
    { name: 'expired', sessions: [pane(1, 'working')] }, { name: 'silent', sessions: null },
  ] } }));
  await page.getByRole('button', { name: 'Capacity', exact: true }).click();
  const row = (host: string) => page.locator(`[data-machine="${host}"] summary`);
  await expect(row('mixed')).toContainText('1 running');
  await expect(row('mixed').locator('.warn')).toHaveText('1 failed');
  await expect(row('mixed')).not.toContainText('Idle');
  await expect(row('expired')).toContainText('No current check');
  await expect(row('expired')).toContainText('1 working');
  await expect(row('silent')).toContainText('Sessions unavailable');
  down = true;
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  await expect(row('mixed')).toContainText('Sessions unavailable');
  await expect(page.locator('.capacity')).not.toContainText('Offline');
});

test('a blocked Pi credit never becomes startable when its reading fails or expires', async ({ page }) => {
  await page.clock.install();
  const at = Date.now();
  let down = false;
  await connectPiCredits(page, route => down ? route.fulfill({ status: 503 }) : route.fulfill({ json: { updated_at: at, accounts: [], credits: [
    { host: 'local', cli: 'pi', checked_at: at, ...piCredit(at, { key_status: 'suspended' }) },
    { host: 'laptop', cli: 'pi', checked_at: at, ...piCredit(at) },
  ] } }), at);
  const { exact, start } = await openCapacity(page);
  const pi = (host: string) => start(host).getByTitle('Pi can start');
  await exact.locator('summary').click();
  await expect(start('local')).toContainText('suspended');
  await expect(pi('laptop')).toBeVisible();
  await expect(exact).toContainText('laptop · Active');
  down = true;
  await page.clock.fastForward(16_000);
  for (const host of ['local', 'laptop']) {
    await expect(start(host)).toContainText('credit unknown');
    await expect(pi(host)).toHaveCount(0);
  }
  await expect(exact).toContainText('laptop · Stale');
  await expect(exact).not.toContainText('Active');
  down = false;
  await page.clock.fastForward(16_000);
  await expect(pi('laptop')).toBeVisible();
  await page.clock.fastForward(1_210_000);
  await expect(start('local')).toContainText('credit unknown');
  await expect(pi('local')).toHaveCount(0);
});

for (const width of [390, 1280]) test(`the Pi balance comes from an eligible machine and explains its spend at ${width}px`, async ({ page }) => {
  await page.setViewportSize({ width, height: 844 });
  await page.clock.install();
  const at = Date.now();
  const none = { model_credits: [], spending_limit: null };
  const data = await connectPiCredits(page, route => route.fulfill({ json: { updated_at: at, accounts: [], credits: [
    { host: 'local', cli: 'pi', checked_at: at, ...piCredit(at - 1000, { ...none, balance_micros: 19_000_000, available_balance_micros: 3_000_000 }) },
    { host: 'laptop', cli: 'pi', checked_at: at, ...piCredit(at - 2000, { balance_micros: 0, available_balance_micros: 0, model_credits: [{ remaining_micros: 5_000_000, expires_at: at + 25_000 }],
      spending_limit: { enforcement: 'soft', daily: { limit_micros: 1_500_000, spent_micros: 2_000_000, remaining_micros: 0, resets_at: at + 86_400_000 }, weekly: null, monthly: null, as_of: at } }) },
    { host: 'server', cli: 'pi', checked_at: at, ...piCredit(at, { ...none, balance_micros: 99_000_000, available_balance_micros: 99_000_000 }) },
  ] } }), at, d => { d.seat.machines[2].agents[0].availability = 'Skipped'; });
  const { pi, exact } = await openCapacity(page);
  await expect(pi).toContainText('$3.00 available · local');
  await expect(pi).not.toContainText('$99');
  await exact.locator('summary').click();
  await expect(exact).toContainText('$2.000000 spent of $1.500000 · $0.000000 remaining');
  await expect(exact).toContainText('No spending limit');
  await expect(exact).toContainText('No model credits');
  data.seat!.machines![0]!.agents[0]!.availability = 'Skipped';
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(pi).toContainText('$0.00 credit · laptop');
  await expect(pi.locator('b')).not.toHaveClass(/empty/);
  await page.clock.fastForward(31_000);
  await expect(pi).toContainText('no credit');
  await expect(pi.locator('b')).toHaveClass(/empty/);
  data.seat!.machines![1]!.agents[0]!.availability = 'Skipped';
  await page.evaluate(() => window.dispatchEvent(new Event('online')));
  await expect(pi).toContainText('No eligible reading');
  await expect(pi).not.toContainText('$');
});

test('an opened machine shows the quota evidence of its own survey', async ({ page }) => {
  const at = Date.now();
  let checked = at;
  const survey = (host: string, positive: boolean) => ({ host, checked_at: checked, cli: 'codex', fresh: true, quota: { updated_at: at, reset_at: null, positive } });
  let down = false;
  const data = await connectPiCredits(page, route => down ? route.fulfill({ status: 503 }) : route.fulfill({ json: { updated_at: at, accounts: [], surveys: [survey('local', true), survey('laptop', false)] } }), at);
  await openCapacity(page);
  const cell = (host: string) => page.locator(`[data-machine="${host}"] [data-cli=codex]`);
  const refresh = () => page.evaluate(() => { window.dispatchEvent(new Event('online')); document.dispatchEvent(new Event('visibilitychange')); });
  await page.locator('[data-machine=local] > summary').click();
  await expect(cell('local')).toContainText('Quota here: OK, read');
  await expect(cell('laptop')).toContainText('Quota here: Limit, read');
  await expect(cell('server')).toContainText('Quota here: unconfirmed');
  data.seat!.machines![0]!.checked_at = at + 1;
  await refresh();
  await expect(cell('local')).toContainText('Quota here: unconfirmed');
  checked = at + 1;
  await refresh();
  await expect(cell('local')).toContainText('Quota here: OK, read');
  down = true;
  await refresh();
  await expect(cell('local')).toContainText('Quota here: Stale, read');
});

test('Capacity fits its columns at every width', async ({ page }) => {
  await page.clock.setFixedTime(ATLAS_NOW);
  await connectOverlord(page, route => route.fulfill({ json: ATLAS_LIMITS }), true, data => { data.seat = structuredClone(ATLAS_MACHINES.seat); });
  await page.route('**/api/sidebar', route => route.fulfill({ json: { hosts: ATLAS_HOSTS } }));
  await page.getByRole('button', { name: 'Capacity', exact: true }).click();
  await expect(page.locator('.capacity')).toContainText('5 working');
  for (const width of [390, 768, 900, 1024, 1180, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    await expect(page.locator('.capacity')).toBeInViewport();
    expect(await page.locator('#RailPanel').evaluate(panel => [panel, ...panel.querySelectorAll('section, summary, summary > *, .quota, .quota > *, .window')]
      .filter(el => el.getClientRects().length && ((getComputedStyle(el).display !== 'inline' && el.scrollWidth > el.clientWidth) || el.getBoundingClientRect().right > innerWidth))
      .map(el => el.className + ' ' + el.textContent)), `overflow at ${width}px`).toEqual([]);
  }
});

test('a suspended credit does not hide that the profile is not allowed', async ({ page }) => {
  const at = Date.now();
  await connectPiCredits(page, route => route.fulfill({ json: { updated_at: at, accounts: [], credits: [{ host: 'local', cli: 'pi', checked_at: at, ...piCredit(at, { key_status: 'suspended' }) }] } }), at, data => {
    data.seat.machines[0].agents[0].availability = 'Profile not allowed';
    data.seat.machines[0].agents[0].route = { profile: 'pi', provider: 'opengateway', readable: false, listed: false };
  });
  const { start } = await openCapacity(page);
  await expect(start('local')).toContainText('not on the allowlist');
  await expect(start('local')).not.toContainText('suspended');
});
