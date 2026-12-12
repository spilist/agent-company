import { test, expect } from '@playwright/test';
import { resolve } from 'node:path';
import type { Frame, Thread, Workspace } from '../src/workspace.ts';

const before = '2026-12-06T02:43:06.856Z';
const framed = '2026-12-06T02:43:37.576Z';
const assessed = '2026-12-06T02:43:59.197Z';
const refreshed = '2026-12-06T02:44:00.000Z';

function observation() {
  const basis = { context_revision: 1, coverage: { count: 1, digest: 'unchanged-source', last_message: 'request' }, previous: null, task: null, mission_revision: null };
  const thread: Thread = { id: 'conversation', target: { kind: 'main' }, revision: 1, generation: 1, session: 'owner', route_role: 'main', coverage: basis.coverage, basis, status: { state: 'main_to_resolve', label: 'Main to resolve', needs_me: false, also_needs_me: false }, interpretation: { frame: 'frame', current: true } };
  const frame: Frame = { id: 'frame', thread: thread.id, actor: 'owner', basis: structuredClone(basis), title: 'Assess the result', summary: 'Technical assessment is pending.', next: 'The consumer assesses the report.', attention: 'main', links: [{ kind: 'task', id: 'work' }], evidence: [], recorded_at: framed };
  const entry = (object: string, recorded_at: string) => ({ sequence: 1, request: { key: 'record', actor: 'consumer', command: {} }, receipt: { object, recorded_at } });
  const data: Workspace = { schema: 'ac.workspace.v3', actor: 'owner', sessions: [], grants: [], commissions: [], questions: [], decisions: [], interpretations: [], frames: [frame], threads: [thread], goals: [{ mission: 'goal', repository: 'ac', title: 'Goal', closed: false, met: 0, dropped: 0, untouched: false, work: [{ task: 'work', repository: 'ac', title: 'Work', judge: 'consumer', phase: 'reported', label: 'Needs consumer assessment', standing: 'Awaiting judgement', undecided: false, conditions: [{ text: 'Work', square: 'unmet' }] }] }], links: [], repositories: [{ slug: 'ac', remote: null, actor: 'upgrade', reason: 'Home', recorded_at: '2026-12-09T00:00:00.000Z', checkout: true, areas: [] }], boards: { no_area: { goals: 1, threads: 1 }, list: [{ key: 'mission:goal', kind: 'goal', repository: 'ac', title: 'Goal', threads: [], goals: [], readings: [] }, { key: 'other', kind: 'other', repository: null, title: 'Everything else', threads: ['conversation'], goals: [], readings: [] }] }, comments: [], wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, delivery: { attempts: [], receivers: [], pending: [] }, wip: { max_open_goals: 5, open_goals: 1, full: false }, retro: { time_kst: '09:00', period_hours: 24, latest: null }, journal: {
    schema: 'ac.journal.v1', store: 'test-only', observed_at: assessed, missions: [{ id: 'goal', revisions: [] }],
    tasks: [{ id: 'work', mission: 'goal', state: { phase: 'reported', revision: 2, generation: 2 }, current_sortie: 'sortie', latest_report: 'report', reference: null, revisions: [], sorties: [], reports: [], assessments: [] }],
    entries: [entry('work', before)],
  } };
  return { data, thread, frame, entry };
}

test('the board and conversation follow the reported currency of an interpretation, including after reload', async ({ page }) => {
  const { data, thread, frame, entry } = observation();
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

  task.state.phase = 'accepted'; Object.assign(data.goals[0]!, { closed: true, met: 1 }); Object.assign(data.goals[0]!.work[0]!, { label: 'Complete', standing: 'Your decision', undecided: true });
  task.assessments.push({ id: 'assessment', report: 'report', basis: { mission_revision: 1, revision: 2, generation: 2 }, consumer: 'consumer', verdict: 'accept', summary: 'Accepted technical result.', evidence: [], recorded_at: assessed });
  data.journal.entries.push(entry(task.id, assessed));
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
  expect(commands).toEqual([]);
});

test('real Overlord pane tree and keyboard work with a board composer on a phone', async ({ browser }, info) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  const { data } = observation();
  data.overlord = 'https://overlord.test';
  await page.setViewportSize({ width: 390, height: 844 });
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  await page.route('https://workspace.test/agent-company/**', async route => {
    const path = new URL(route.request().url()).pathname.slice('/agent-company/'.length);
    if (path === 'api/state') await route.fulfill({ json: data });
    else if (path === 'api/sidebar') await route.fulfill({ json: { host: 'machine', sessions: [{ pane: '%1', target: 'work:0.0', agent: 'codex', cwd: '/work/project', state: 'idle', pending_questions: 0 }] } });
    else if (path === 'api/quotas') await route.fulfill({ json: { accounts: [{ id: 'muse-offline', provider: 'muse', updated_at: Date.now(), windows: [], error: 'usage unavailable' }, { id: 'codex-stale', provider: 'codex', windows: [{ label: '5h', remaining: 40, resets_at: Math.floor(Date.now() / 1000) + 7200 }], banked: null, banked_expires_at: null, banked_expiries: [], updated_at: Date.now() - 60 * 60 * 1000, error: 'stale read' }, { id: 'claude-fresh', provider: 'claude', windows: [{ label: '5h', remaining: 80, resets_at: Math.floor(Date.now() / 1000) + 7200 }], banked: null, banked_expires_at: null, banked_expiries: [], updated_at: Date.now(), error: '' }], shared_accounts: [], updated_at: Date.now() } });
    else if (path === 'api/identity') await route.fulfill({ status: 404 });
    else if (path.startsWith('api/')) await route.fulfill({ status: 405 });
    else await route.fulfill({ path: resolve('dist/workspace', path.startsWith('_app/') || path === 'theme-init.js' ? path : 'index.html') });
  });
  await page.goto('https://workspace.test/agent-company/');
  await page.getByLabel('Access key', { exact: true }).fill('test');
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  const usage = page.getByRole('button', { name: 'Tokens' });
  await usage.tap();
  await expect(page.locator('.tokens')).toBeInViewport();
  await expect(page.locator('.tokens')).toContainText('Claude 5h 80% left');
  await page.keyboard.press('Escape');
  await expect(page.locator('.tokens')).toBeHidden();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByLabel('Collapse the sidebar').click();
  await usage.click();
  await expect(page.locator('.tokens')).toBeInViewport();
  await page.getByLabel('Expand the sidebar').click();
  await expect(page.locator('.tokens')).toHaveCount(1);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole('button', { name: 'Boards and decisions' }).click();
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(page.getByLabel('Overlord terminals').locator('[data-tree-id="machine|%1"]')).toBeVisible();
  await expect(page.getByLabel('Find a conversation')).toHaveCount(0);
  // External review: on HTTP success only the stale account is marked stale, not the fresh one.
  await expect(page.locator('.tokens')).toContainText('stale');
  await expect(page.locator('.tokens')).toContainText('Claude 5h 80% left');
  expect((await page.locator('.tokens').innerText()).split('stale').length - 1).toBe(1);
  await page.getByRole('button', { name: 'Terminals', exact: true }).click();
  await expect(page.getByLabel('Find a conversation')).toBeVisible();
  await expect(page.getByLabel('Overlord terminals')).toHaveCount(0);
  await page.getByRole('button', { name: 'Boards and decisions' }).click();
  await page.getByRole('region', { name: 'Everything else whiteboard', exact: true }).getByRole('link', { name: 'Everything else', exact: true }).click();
  // The board composer is always open now: no button tap is needed to reach it.
  await page.getByRole('button', { name: 'Toggle virtual keyboard' }).tap();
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
  await page.getByRole('button', { name: 'Toggle virtual keyboard' }).click();
  const editor = page.getByLabel('New post-it', { exact: true });
  await expect(editor).toHaveValue('하');
  await editor.fill('A👩‍💻');
  await editor.evaluate((node: HTMLTextAreaElement) => { node.setSelectionRange(node.value.length, node.value.length); node.dispatchEvent(new Event('select')); });
  await page.getByRole('button', { name: 'Toggle virtual keyboard' }).click();
  await keyboard.getByRole('button', { name: 'Backspace', exact: true }).click();
  await expect(editor).toHaveValue('A');
  await page.getByRole('button', { name: 'Toggle virtual keyboard' }).tap();
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator('.note-content').first().click();
  await page.getByLabel('Collapse the sidebar').click();
  await usage.click();
  await page.keyboard.press('Escape');
  await expect(page.locator('.tokens')).toBeHidden();
  await expect(usage).toBeFocused();
  await expect(page.getByLabel('Selected conversation')).toBeVisible();
  await page.route('**/api/quotas', route => route.fulfill({ status: 403 }));
  await page.reload();
  await usage.click();
  await expect(page.locator('.tokens')).toHaveText('Tokens: not connected');
  const from = new URL(page.url());
  await page.getByLabel('Terminals', { exact: true }).click();
  await page.route('https://overlord.test/**', route => route.fulfill({ body: 'Terminal' }));
  await page.locator('[data-tree-id="machine|%1"]').click();
  await expect(page).toHaveURL(`https://overlord.test/t/machine/1?from=${encodeURIComponent(from.origin + from.pathname)}`);
  await context.close();
});
