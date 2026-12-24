import { DatabaseSync } from 'node:sqlite';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shot } from './comment-fixture.ts';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { Fixture, nextPoll, pauseClock } from './workspace-fixture.ts';
import { lastChecked } from '../src/goals.ts';
import { clock } from '../src/workspace.ts';

const handset = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Settings', exact: true });
const flip = (page: Page, name: string) => dialog(page).getByRole('switch', { name, exact: true });
const row = (page: Page, name: string) => dialog(page).locator('.row', { has: page.locator('.about > span').getByText(name, { exact: true }) }).filter({ visible: true });
const firstRead = (page: Page) => page.getByRole('button', { name: 'Open goals and conversations', exact: true });
const long = ['agy@desk', 'claude@desk', 'claude@old-laptop', 'codex@desk', 'muse', 'opencode@laptop'];

async function twoMachines(f: Fixture, skip = long) {
  await f.start();
  const checked_at = Date.now();
  const ready = { profile: 'recognized', observer: true, configured: true, quota: { positive: true, updated_at: checked_at, reset_at: null } };
  const spent = { ...ready, quota: { ...ready.quota, positive: false } };
  writeFileSync(join(f.store, 'worker-local.json'), JSON.stringify([{ host: 'desk', checked_at, agents: { codex: ready, claude: spent } }, ['laptop']]));
  writeFileSync(join(f.store, 'worker-peers.json'), JSON.stringify({ laptop: { host: 'laptop', checked_at, agents: { codex: ready } } }));
  await f.apply('commander', { operation: 'seat_loop', enabled: true, skip, reason: 'Set up', expected: 0 });
}
const commands = (page: Page) => {
  const sent: Record<string, unknown>[] = [];
  page.on('request', r => { if (r.url().endsWith('/api/commands')) sent.push(r.postDataJSON().command); });
  return sent;
};
// Holds every command until released, so a test decides what happens before one reaches the server.
async function holdCommands(page: Page) {
  const gate = Promise.withResolvers<void>();
  await page.route('**/api/commands', async route => { await gate.promise; await route.fallback().catch(() => {}); });
  return gate.resolve;
}
// A person reads the word on a switch, a screen reader its state.
async function reads(control: Locator, on: boolean, timeout = 10000) {
  await expect(control).toHaveText(on ? 'On' : 'Off', { timeout });
  await expect(control).toHaveAttribute('aria-checked', String(on));
}
const everywhere = (page: Page) => dialog(page).locator('summary').filter({ hasText: 'Every machine' });

test('a phone opens Settings on the first view alone and changes automatic starts by tapping', async ({ browser }, info) => {
  const f = new Fixture(), context = await browser.newContext(handset), page = await context.newPage();
  let boards = 0, release = () => {};
  const slow = new Promise<void>(resolve => { release = resolve; });
  try {
    await twoMachines(f);
    const checks = new DatabaseSync(join(f.store, 'worker-resume.sqlite'), { timeout: 10000 });
    checks.exec("CREATE TABLE IF NOT EXISTS seat_state(key TEXT PRIMARY KEY, value TEXT NOT NULL); INSERT INTO seat_state VALUES('reason', 'no_work'), ('reason_at', '2026-01-05 12:00:00')");
    checks.close();
    await page.route('**/api/state', async route => { if (route.request().headers()['ac-view'] === 'board') { boards++; await slow; } await route.fallback().catch(() => {}); });
    const sent = commands(page);
    await f.openAuthenticated(page);
    await expect(firstRead(page)).toBeVisible();
    await page.getByRole('button', { name: 'Settings', exact: true }).tap();
    await expect(dialog(page)).toBeVisible({ timeout: 1000 });
    await expect(row(page, 'Automatic starts').locator('small')).toHaveText('Cannot check: needs AC_SEAT_KEY');
    await dialog(page).locator('summary').filter({ hasText: 'desk' }).tap();
    await reads(flip(page, 'Claude on desk'), false);
    await expect(flip(page, 'Muse on desk')).toBeDisabled();
    await expect(row(page, 'Claude is off on old-laptop')).toContainText('Turns nothing off: unknown machine.');
    // Neither tap loses an entry that no switch here stands for.
    await flip(page, 'Claude on desk').tap();
    await flip(page, 'Codex on desk').tap();
    await expect.poll(() => sent.length).toBe(2);
    await expect(row(page, 'Codex')).not.toContainText('Saving…');
    await expect(row(page, 'Claude').locator('small')).toHaveText('May not start: limit reached');
    await reads(flip(page, 'Codex on desk'), true);
    expect(sent).toEqual([
      { operation: 'seat_loop', enabled: true, skip: long.filter(e => e !== 'claude@desk'), reason: 'Settings: claude on at desk', expected: 1 },
      { operation: 'seat_loop', enabled: true, skip: ['agy@desk', 'claude@old-laptop', 'muse', 'opencode@laptop'], reason: 'Settings: codex on at desk', expected: 2 },
    ]);
    // A removed entry keeps its place, so the next tap cannot land on another setting.
    const place = await row(page, 'Goal limit').boundingBox();
    await dialog(page).getByRole('button', { name: 'Remove claude@old-laptop', exact: true }).tap();
    await expect(dialog(page).getByRole('button', { name: 'Put back claude@old-laptop', exact: true })).toBeEnabled();
    expect(await row(page, 'Goal limit').boundingBox()).toEqual(place);
    await everywhere(page).tap();
    await flip(page, 'Muse on every machine').tap();
    await reads(flip(page, 'Muse on desk'), true);
    await flip(page, 'Codex on desk').tap();
    await flip(page, 'Automatic starts').tap();
    await expect.poll(async () => (await f.state()).seat).toMatchObject({ enabled: false, skip: ['agy@desk', 'codex@desk', 'opencode@laptop'], version: 7 });
    await reads(flip(page, 'Automatic starts'), false);
    await expect(row(page, 'Automatic starts').locator('small')).toHaveText(/^Last checked [^:]*Jan[^:]*:\d\d[^:]*: no task was ready$/);
    await shot(page, info, 'settings-390');
    const small = await dialog(page).evaluate(el => Array.from(el.querySelectorAll('button, select, input, textarea, summary')).filter(c => { const r = c.getBoundingClientRect(); return r.width && (r.height < 44 || r.width < 44); }).map(c => c.outerHTML.slice(0, 90)));
    expect(small).toEqual([]);
    const close = dialog(page).getByRole('button', { name: 'Close', exact: true });
    expect((await close.boundingBox())!.y).toBeGreaterThan(844 * 2 / 3);
    await close.tap();
    await expect(dialog(page)).toHaveCount(0);
    await expect(firstRead(page)).toBeEnabled();
    expect(boards).toBe(0);
  } finally { release(); await context.close(); await f.close(); }
});

test('a switch changed somewhere else first says so in its row and shows the value now', async ({ page }) => {
  const f = new Fixture();
  try {
    await twoMachines(f, ['codex@desk', 'muse']);
    await pauseClock(page);
    await f.connect(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const machine = dialog(page).locator('summary').filter({ hasText: 'desk' }), folded = async (...on: string[]) => {
      await machine.click();
      await expect(flip(page, 'Claude on desk')).toBeHidden();
      await expect(machine.locator('small')).toHaveText(`On: ${on.join(', ')}`);
      await machine.click();
    };
    await machine.click();
    await folded('Pi', 'Claude', 'OpenCode', 'agy');
    await reads(flip(page, 'Claude on desk'), true);
    // The page has not read this change when the switch is tapped.
    await f.apply('commander', { operation: 'seat_loop', enabled: false, skip: ['codex@desk', 'codex@laptop'], reason: 'From elsewhere', expected: 1 });
    const refused = page.waitForResponse('**/api/commands');
    await flip(page, 'Claude on desk').click();
    const response = await refused;
    expect(response.request().postDataJSON().command).toEqual({ operation: 'seat_loop', enabled: true, skip: ['codex@desk', 'muse', 'claude@desk'], reason: 'Settings: claude off at desk', expected: 1 });
    expect(response.status()).toBe(409);
    await expect(row(page, 'Claude').getByRole('alert')).toHaveText('Not saved: it was changed somewhere else first. This is the value now.');
    await reads(flip(page, 'Claude on desk'), true);
    await reads(flip(page, 'Automatic starts'), false);
    await reads(flip(page, 'Muse on desk'), true);
    await folded('Pi', 'Claude', 'Muse', 'OpenCode', 'agy');
    expect((await f.state()).seat).toMatchObject({ enabled: false, skip: ['codex@desk', 'codex@laptop'], version: 2 });
    await flip(page, 'Claude on desk').click();
    await reads(flip(page, 'Claude on desk'), false);
    await expect(row(page, 'Claude').getByRole('alert')).toHaveCount(0);
    await expect.poll(async () => (await f.state()).seat).toMatchObject({ enabled: false, skip: ['claude@desk', 'codex@desk', 'codex@laptop'], version: 3 });
    await folded('Pi', 'Muse', 'OpenCode', 'agy');
    // An open screen follows a later change, also back to what it saved itself.
    for (const [expected, enabled] of [[3, true], [4, false]] as const) {
      await f.apply('commander', { operation: 'seat_loop', enabled, skip: ['codex@desk'], reason: 'From elsewhere', expected });
      // A poll that falls into a read still on its way asks nothing, so the paused clock moves until one does.
      await expect(async () => { await nextPoll(page); await reads(flip(page, 'Automatic starts'), enabled, 1000); }).toPass({ timeout: 15000 });
    }
  } finally { await f.close(); }
});

test('on the first view a refused switch says it is reading the value until a fresh read shows it', async ({ browser }) => {
  const f = new Fixture(), context = await browser.newContext(handset), page = await context.newPage();
  let held: Promise<void> | undefined, release = () => {};
  try {
    await twoMachines(f, []);
    await page.route('**/api/state', async route => { await held; await route.fallback().catch(() => {}); });
    await f.openAuthenticated(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).tap();
    const starts = flip(page, 'Automatic starts');
    await reads(starts, true);
    held = new Promise<void>(resolve => { release = resolve; });
    await f.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From elsewhere', expected: 1 });
    await starts.tap();
    const said = row(page, 'Automatic starts').getByRole('alert');
    await expect(said).toHaveText('Not saved: it was changed somewhere else first. Reading the value now…');
    await expect(starts).toBeDisabled();
    await dialog(page).getByRole('button', { name: 'Close', exact: true }).tap();
    await page.getByRole('button', { name: 'Settings', exact: true }).tap();
    await expect(said).toHaveText('Not saved: it was changed somewhere else first. Reading the value now…');
    await expect(starts).toBeDisabled();
    release();
    await expect(said).toHaveText('Not saved: it was changed somewhere else first. This is the value now.');
    await everywhere(page).tap();
    await reads(flip(page, 'Muse on every machine'), false);
    await reads(starts, true);
    await expect(starts).toBeEnabled();
    expect((await f.state()).seat).toMatchObject({ enabled: true, skip: ['muse'], version: 2 });
  } finally { release(); await context.close(); await f.close(); }
});

test('from an empty store a CLI is turned off for every machine and on again, and starts go on and off', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.connect(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const starts = flip(page, 'Automatic starts'), muse = flip(page, 'Muse on every machine');
    await reads(starts, false);
    await everywhere(page).click();
    await reads(muse, true);
    const steps = [[starts, true, []], [muse, true, ['muse']], [starts, false, ['muse']], [muse, false, []]] as const;
    for (const [i, [control, enabled, skip]] of steps.entries()) {
      await control.click();
      await expect.poll(async () => (await fixture.state()).seat).toMatchObject({ enabled, skip, version: i + 1 });
      await expect(control).toBeEnabled();
      await reads(starts, enabled);
      await reads(muse, !skip.length);
    }
    await muse.click();
    await expect.poll(async () => (await fixture.state()).seat).toMatchObject({ enabled: false, skip: ['muse'], version: 5 });
  } finally { await fixture.close(); }
});

test('nothing is sent on a value another device changed while the save before it was held', async ({ page }) => {
  const f = new Fixture();
  try {
    await twoMachines(f, []);
    await f.connect(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const sent = commands(page), release = await holdCommands(page), starts = flip(page, 'Automatic starts');
    await dialog(page).locator('summary').filter({ hasText: 'desk' }).click();
    await flip(page, 'Claude on desk').click();
    await expect(row(page, 'Claude')).toContainText('Saving…');
    await expect(starts).toBeDisabled();
    await starts.click({ force: true });
    await f.apply('commander', { operation: 'seat_loop', enabled: false, skip: [], reason: 'Off from phone', expected: 1 });
    release();
    await expect(row(page, 'Claude').getByRole('alert')).toHaveText('Not saved: it was changed somewhere else first. This is the value now.');
    await expect(starts).toBeEnabled();
    await reads(starts, false);
    expect(sent).toHaveLength(1);
    expect((await f.state()).seat).toMatchObject({ enabled: false, skip: [], version: 2 });
  } finally { await f.closeRouted(page); }
});

test('a saved goal limit stays marked until a later read, which wins also when it says the old value', async ({ browser }) => {
  const f = new Fixture(), context = await browser.newContext(handset), page = await context.newPage();
  let held: Promise<void> | undefined, release = () => {};
  try {
    await twoMachines(f, []);
    await page.route('**/api/state', async route => { await held; await route.fallback().catch(() => {}); });
    await f.openAuthenticated(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).tap();
    const limit = dialog(page).getByRole('status', { name: 'Goal limit', exact: true }), raise = dialog(page).getByRole('button', { name: 'Raise the goal limit', exact: true });
    held = new Promise<void>(resolve => { release = resolve; });
    await raise.tap();
    await expect.poll(async () => (await f.state()).wip.max_open_goals).toBe(6);
    await expect(limit).toHaveText('6');
    await expect(row(page, 'Goal limit')).toContainText('Saving…');
    await expect(raise).toBeDisabled();
    await f.apply('commander', { operation: 'wip', limit: 5, reason: 'From elsewhere' });
    release();
    await expect(limit).toHaveText('5');
    await expect(raise).toBeEnabled();
    await expect(row(page, 'Goal limit')).not.toContainText('Saving…');
  } finally { release(); await context.close(); await f.close(); }
});

test('Disconnect right after a tap leaves the value of the server after connecting again', async ({ browser }) => {
  const f = new Fixture(), context = await browser.newContext(handset), page = await context.newPage();
  try {
    await twoMachines(f, []);
    await f.openAuthenticated(page);
    const key = await page.evaluate(() => Object.values(sessionStorage).join('\n'));
    await page.getByRole('button', { name: 'Settings', exact: true }).tap();
    const limit = dialog(page).getByRole('status', { name: 'Goal limit', exact: true });
    const release = await holdCommands(page);
    await dialog(page).getByRole('button', { name: 'Raise the goal limit', exact: true }).tap();
    await dialog(page).getByRole('button', { name: 'Disconnect', exact: true }).tap();
    const saved = page.waitForResponse('**/api/commands');
    release();
    await saved;
    await page.getByLabel('Access key').fill(key);
    await page.getByRole('button', { name: 'Connect', exact: true }).tap();
    await page.getByRole('button', { name: 'Settings', exact: true }).tap();
    await expect(limit).toHaveText(String((await f.state()).wip.max_open_goals));
    await expect(limit).toHaveText('6');
    await expect(row(page, 'Goal limit')).not.toContainText('Saving…');
  } finally { await f.closeRouted(page); await context.close(); }
});

test('an untouched Settings screen follows another writer but an older edit cannot replace their change', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await pauseClock(page);
    await fixture.connect(page);
    const gear = page.getByRole('button', { name: 'Settings', exact: true }), starts = flip(page, 'Automatic starts');
    const off = (cli: string) => dialog(page).getByRole('switch', { name: `${cli} on every machine`, exact: true, checked: false });
    const follow = (cli: string) => expect(async () => { await nextPoll(page); await expect(off(cli)).toBeVisible({ timeout: 1000 }); }).toPass({ timeout: 15000 });
    await gear.click();
    await everywhere(page).click();
    // The writer updates behind the screen's back before the edit.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From elsewhere', expected: 0 });
    await follow('Muse');
    await reads(starts, true);
    const saved = page.waitForResponse('**/api/commands');
    await starts.click();
    expect((await saved).ok()).toBe(true);
    await reads(starts, false);
    expect((await fixture.state()).seat).toMatchObject({ enabled: false, skip: ['muse'], version: 2 });

    // This time the other writer acts after the local edit.
    await page.reload();
    await gear.click();
    await everywhere(page).click();
    await reads(starts, false);
    await expect(off('Muse')).toBeVisible();
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['codex'], reason: 'From phone', expected: 2 });
    await follow('Codex');
    await reads(starts, true);
    const refused = page.waitForResponse('**/api/commands');
    // The refusal must reveal a further update without a polling tick.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['claude'], reason: 'Second update', expected: 3 });
    await starts.click();
    const response = await refused;
    expect(response.request().postDataJSON().command).toEqual({ operation: 'seat_loop', enabled: false, skip: ['codex'], reason: 'Settings: automatic starts off', expected: 3 });
    expect(response.status()).toBe(409);
    await expect(row(page, 'Automatic starts').getByRole('alert')).toHaveText('Not saved: it was changed somewhere else first. This is the value now.');
    await reads(starts, true);
    await expect(off('Claude')).toBeVisible();
    await expect(off('Codex')).toHaveCount(0);
    expect((await fixture.state()).seat).toMatchObject({ enabled: true, skip: ['claude'], version: 4 });
  } finally { await fixture.close(); }
});

for (const [group, name, entry] of [['Every machine', 'Muse on every machine', 'muse'], ['desk', 'Claude on desk', 'claude@desk']] as const) test(`an idle tab loaded while On keeps Off after turning off ${entry}`, async ({ page }) => {
  const fixture = new Fixture();
  try {
    await twoMachines(fixture, []);
    await fixture.connect(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const starts = flip(page, 'Automatic starts');
    await reads(starts, true);
    // Another device turns it off; this tab receives the new state.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: false, skip: [], reason: 'Off from phone', expected: 1 });
    await reads(starts, false, 15000);
    await dialog(page).locator('summary').filter({ hasText: group }).click();
    await flip(page, name).click();
    await expect.poll(async () => (await fixture.state()).seat).toMatchObject({ enabled: false, skip: [entry], version: 3 });
    await expect(flip(page, name)).toBeEnabled();
    await reads(flip(page, name), false);
    await reads(starts, false);
  } finally { await fixture.close(); }
});

test('an unconfirmed save is still offered for Retry after a reload on a phone', async ({ browser }) => {
  const f = new Fixture(), context = await browser.newContext(handset), page = await context.newPage();
  try {
    await twoMachines(f, []);
    await page.route('**/api/commands', route => route.fulfill({ status: 502, body: '' }));
    await f.openAuthenticated(page);
    const gear = page.getByRole('button', { name: 'Settings', exact: true }), starts = flip(page, 'Automatic starts');
    const retry = dialog(page).getByRole('button', { name: 'Retry saved submission', exact: true });
    await gear.tap();
    await starts.tap();
    await expect(row(page, 'Automatic starts').getByRole('alert')).toHaveText('No answer came, so this may not be saved. Retry above.');
    await expect(retry).toBeVisible();
    await page.reload();
    await gear.tap();
    await expect(retry).toBeVisible();
    await expect(starts).toBeDisabled();
    await page.unroute('**/api/commands');
    await retry.tap();
    await expect.poll(async () => (await f.state()).seat).toMatchObject({ enabled: false, version: 2 });
    await reads(starts, false);
    await expect(starts).toBeEnabled();
  } finally { await f.closeRouted(page); await context.close(); }
});

test('turning a CLI off on every machine replaces its entries for single machines in the same save', async ({ page }) => {
  const f = new Fixture();
  try {
    await twoMachines(f, ['claude@desk', 'claude@laptop', 'codex@desk']);
    writeFileSync(join(f.store, 'worker-peers.json'), '{}');
    await f.connect(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const sent = commands(page), claude = flip(page, 'Claude on every machine');
    await everywhere(page).click();
    await reads(claude, true);
    await claude.click();
    await expect.poll(async () => (await f.state()).seat).toMatchObject({ enabled: true, skip: ['claude', 'codex@desk'], version: 2 });
    await expect(claude).toBeEnabled();
    await reads(claude, false);
    expect(sent).toEqual([{ operation: 'seat_loop', enabled: true, skip: ['codex@desk', 'claude'], reason: 'Settings: claude off at every machine', expected: 1 }]);
    // What the save replaced is named, and can be put back once the CLI is on everywhere again.
    const back = (host: string) => dialog(page).getByRole('button', { name: `Put back claude@${host}`, exact: true });
    for (const host of ['desk', 'laptop']) {
      await expect(row(page, `Claude was off on ${host}`)).toContainText('Off on every machine now, see above.');
      await expect(back(host)).toBeDisabled();
    }
    await claude.click();
    await expect.poll(async () => (await f.state()).seat).toMatchObject({ skip: ['codex@desk'], version: 3 });
    await back('desk').click();
    await expect.poll(async () => (await f.state()).seat).toMatchObject({ skip: ['claude@desk', 'codex@desk'], version: 4 });
    await expect(row(page, 'Claude is off on desk')).not.toContainText('Turns nothing off');
    await expect(back('laptop')).toBeEnabled();
  } finally { await f.close(); }
});

test('the last check of automatic starts reads as what was recorded', () => {
  const at = '(at 2026-12-22 07:00:00 UTC)', checked = `Last checked ${clock('2026-12-22T07:00:00Z')}: `, slot = 'Slot 1 failed its last preparation';
  for (const [reason, said] of [
    [`no_work ${at}`, `${checked}no task was ready`],
    [`slots_full ${at}. ${slot}`, `${checked}every worker slot is in use. ${slot}`],
    [`ready_held: 2 ready (1 taken, 1 held, 0 without a conversation) ${at}`, `${checked}each ready task is taken, on hold or has no conversation`],
    [`starting ws-one ${at}`, `${checked}a worker start was requested`],
    [`backoff until 2026-12-22 07:04:00 UTC · ws-one: no login ${at}`, `${checked}Next try ${clock('2026-12-22T07:04:00Z')}: ws-one: no login`],
    ['needs AC_SEAT_KEY', 'Cannot check: needs AC_SEAT_KEY'],
    [slot, `No check is recorded. ${slot}`],
    [null, 'No check is recorded.'],
  ] as const) expect(lastChecked({ enabled: true, skip: [], version: 1, reason })).toBe(said);
});

test('each tap on the goal limit saves one step, also when Settings closes, and a refusal is never lost', async ({ browser }) => {
  const f = new Fixture(), context = await browser.newContext(handset), page = await context.newPage();
  try {
    await twoMachines(f);
    const sent = commands(page), gear = page.getByRole('button', { name: 'Settings', exact: true });
    await f.openAuthenticated(page);
    await gear.tap();
    const limit = dialog(page).getByRole('status', { name: 'Goal limit', exact: true }), raise = dialog(page).getByRole('button', { name: 'Raise the goal limit', exact: true });
    await expect(limit).toHaveText('5');
    await raise.tap();
    await expect(limit).toHaveText('6');
    await raise.tap();
    await expect(limit).toHaveText('7');
    await expect.poll(async () => (await f.state()).wip.max_open_goals).toBe(7);
    expect(sent).toEqual([6, 7].map(limit => ({ operation: 'wip', limit, reason: `Settings: goal limit ${limit}` })));
    await expect(raise).toBeEnabled();
    await f.apply('commander', { operation: 'wip', limit: 5, reason: 'From elsewhere' });
    await expect(limit).toHaveText('5');
    await raise.tap();
    await dialog(page).getByRole('button', { name: 'Close', exact: true }).tap();
    await expect.poll(async () => (await f.state()).wip.max_open_goals).toBe(6);
    await expect(firstRead(page)).toBeEnabled();
    let answer = Promise.resolve(), release = () => {};
    await page.route('**/api/commands', async route => { await answer; await route.fulfill({ status: 409, json: { error: 'The limit is held' } }); });
    await gear.tap();
    await expect(limit).toHaveText('6');
    await raise.tap();
    await expect(row(page, 'Goal limit').getByRole('alert')).toHaveText('Not saved: The limit is held');
    await expect(limit).toHaveText('6');
    answer = new Promise<void>(resolve => { release = resolve; });
    await raise.tap();
    await dialog(page).getByRole('button', { name: 'Close', exact: true }).tap();
    release();
    await expect(page.locator('[data-notice="workspace-error"]')).toContainText('Settings: goal limit 7 was not saved. The limit is held');
    // A refusal that comes after Settings was closed and opened again is told in the row.
    answer = new Promise<void>(resolve => { release = resolve; });
    await gear.tap();
    await raise.tap();
    await dialog(page).getByRole('button', { name: 'Close', exact: true }).tap();
    await gear.tap();
    await expect(row(page, 'Goal limit')).toContainText('Saving…');
    release();
    await expect(row(page, 'Goal limit').getByRole('alert')).toHaveText('Not saved: The limit is held');
    await expect(limit).toHaveText('6');
  } finally { await f.closeRouted(page); await context.close(); }
});

test('a setting not read yet says so in its own row while the others work', async ({ browser }, info) => {
  const f = new Fixture(), context = await browser.newContext(handset), page = await context.newPage();
  try {
    await twoMachines(f);
    await page.route('**/api/state', async route => { const response = await route.fetch(); if (!response.ok()) return route.fulfill({ response }); const json = await response.json(); delete json.seat; delete json.home; await route.fulfill({ response, json }); });
    await page.route('**/api/push/settings/*', route => route.fulfill({ status: 503, json: { error: 'Storage is busy' } }));
    await f.openAuthenticated(page);
    await page.getByRole('button', { name: 'Settings', exact: true }).tap();
    for (const name of ['Automatic starts', 'Goal limit', 'Decision alerts']) await expect(row(page, name).locator('small')).toHaveText('Not read yet.');
    await expect(dialog(page).getByRole('combobox', { name: 'Notification delivery', exact: true })).toHaveValue('');
    await expect(dialog(page).getByRole('combobox', { name: 'Notification delivery', exact: true })).toBeDisabled();
    await dialog(page).getByRole('combobox', { name: 'Colour mode', exact: true }).selectOption('dark');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await shot(page, info, 'settings-unread-390');
  } finally { await f.closeRouted(page); await context.close(); }
});

for (const width of [390, 1280]) {
  const viewport = { width, height: width === 390 ? 844 : 800 };
  const screen = { viewport, hasTouch: width === 390, isMobile: width === 390, colorScheme: width === 390 ? 'light' : 'dark' } as const;

  test(`machine evidence stays with its CLI at ${width}px`, async ({ browser }, info) => {
    test.setTimeout(60000);
    const page = await browser.newPage(screen);
    const f = new Fixture();
    try {
      await f.start();
      const write = (name: string, record: unknown) => writeFileSync(join(f.store, name), JSON.stringify(record));
      const checked_at = Date.now();
      const codex = { profile: 'recognized', observer: true, configured: true, quota: { positive: true, updated_at: checked_at, reset_at: null } };
      const missing = { profile: 'missing', observer: false, configured: false, quota: null };
      const claude = { ...codex, quota: { ...codex.quota, positive: false } };
      // An older peer: its OpenCode reports no free route, so it is never offered whatever its quota.
      const opencode = { ...codex, quota: null };
      write('worker-local.json', [{ host: 'local', checked_at, agents: { codex, claude, muse: codex, agy: missing } }, ['laptop', 'server']]);
      const laptop = { host: 'laptop', checked_at, agents: { codex, opencode, muse: { ...missing, profile: 'unchosen' }, claude: { ...missing, profile: 'keyless' } } };
      const route = { profile: 'og', provider: 'gate', readable: false, listed: true };
      const server = { host: 'server', checked_at, agents: { codex: { ...codex, quota: null, route }, claude: { ...codex, quota: null, route }, opencode: missing, muse: { ...missing, profile: 'auth' } } };
      write('worker-peers.json', { laptop, server });
      await page.clock.install();
      await f.connect(page);
      await f.say(page);
      await f.enroll();
      const session = 'fixture-codex';
      const task = (await f.apply(session, { operation: 'open', title: 'Check the install guide', body: 'Read it.', requirements: 'Check prerequisites.', session, consumer: 'commander' })).result.object;
      const basis = async () => (await f.thread(task)).basis.task!.expected;
      const take = await f.apply(session, { operation: 'take', task, expected: await basis() });
      await f.apply(session, { operation: 'report', task, expected: await basis(), sortie: take.result.key, summary: 'Checked.', evidence: [{ reference: 'guide', observation: 'Reviewed.' }] });
      const run = { session, host: 'laptop', agent: 'codex', task, test: true };
      write('worker-runs.json', [run]);
      await page.goto(`${f.origin}/agent-company/`);
      const toggle = page.getByRole('button', { name: 'Capacity', exact: true });
      await expect(page.locator('.capacity')).toBeHidden();
      await toggle.click();
      const machine = (host: string) => page.locator(`[data-machine="${host}"]`);
      const row = (host: string) => machine(host).locator('summary').first();
      const cell = (host: string, cli: string) => machine(host).locator(`[data-cli=${cli}]`);
      const starts = (host: string, name: string) => row(host).locator('.cli').getByTitle(`${name} can start`);
      const code = cell('laptop', 'codex');
      await expect(starts('laptop', 'Codex')).toBeVisible({ timeout: 15000 });
      await expect(starts('server', 'Codex')).toBeVisible();
      await expect(starts('local', 'Codex')).toBeVisible();
      await expect(starts('local', 'Claude')).toHaveCount(0);
      await expect(row('local')).toContainText('limit reached');
      await expect(row('laptop')).toContainText('needs setup');
      await expect(row('laptop')).toContainText('profile needs setup');
      await expect(row('laptop')).toContainText('key missing');
      await expect(row('server')).toContainText('no quota reading');
      await expect(row('server')).not.toContainText('not installed');
      await shot(page, info, `capacity-${width}`);
      await row('server').click();
      await expect(cell('server', 'opencode')).toContainText('on its PATH, nor through the login shell');
      await expect(cell('server', 'codex')).toContainText("It starts without a usage reading because that machine's allowlist names the profile's account.");
      await expect(cell('server', 'codex')).toContainText('Profile og, provider gate');
      await expect(cell('server', 'muse')).toContainText('uses an authentication method other than env_key');
      await row('laptop').click();
      await expect(cell('laptop', 'opencode')).toContainText('set the free-first OpenCode model pair');
      await expect(cell('laptop', 'muse')).toContainText('Set AC_WORKER_PROFILE_MUSE ');
      await expect(cell('laptop', 'claude')).toContainText('ac vault import ac worker-claude.');
      await expect(code).toContainText('Test · ');
      await expect(code).toContainText('Check the install guide');
      await shot(page, info, `reasons-${width}`);
      // The machine's live reading names the agent sessions ac does not know, never the registered one.
      // Each reading is answered from here, so the test decides what the machine says and counts the readings.
      const panes = [
        { pane: '%7', agent: 'codex', state: 'idle', sessions: [], input: false, missing: ['No workspace session is registered with provider session abc'] },
        { pane: '%2', agent: 'codex', state: 'idle', sessions: ['mine'], input: false, receiver: 'approximate', problem: 'Overlord identifies this session only approximately' },
        { pane: '%3', agent: 'codex', state: 'idle', sessions: ['twice'], input: false, receiver: 'ambiguous' },
        { pane: '%1', agent: 'codex', state: 'idle', sessions: ['worker'], input: true }];
      const asked = (age_seconds: number) => ({ ok: true, problem: null, at: 1797583293342, age_seconds });
      const refused = (age_seconds: number) => ({ ok: false, problem: 'Update the peer', at: 1797583893342, age_seconds });
      let settings: unknown = { peer_request: asked(20), peer_refusal: refused(900) };
      let readings = 0;
      // A request the page makes after a reading would have left it: once it is answered, a reading made before it has been counted.
      await page.route('**/settled', route => route.fulfill({ json: {} }));
      const settled = () => page.evaluate(() => fetch('/settled').then(() => undefined, () => undefined));
      await page.route('**/api/reach?host=local', route => { readings += 1; return settings ? route.fulfill({ json: { hosts: [{ name: 'local', reached: true, error: null, panes, settings }] } }) : undefined; });
      await page.route('**/api/reach?host=laptop', route => route.fulfill({ json: { hosts: [] } }));
      await row('local').click();
      const strangers = machine('local').getByLabel('Sessions ac cannot reach');
      const names = ['codex · %7 · idle · not registered', 'codex · %2 · idle · registered as mine, approximate', 'codex · %3 · idle · registered as twice, ambiguous'];
      await expect(strangers.locator('summary')).toHaveText(names);
      await expect(strangers).not.toContainText('last asked');
      await expect(strangers).not.toContainText('refused one of its workers');
      expect(readings).toBe(1);
      // Nothing in the list changes from here on: the open panel reads again by itself after 30 seconds
      // and reports a loop that has gone quiet without claiming that it stopped.
      settings = { peer_request: asked(900), peer_refusal: refused(900) };
      await page.clock.fastForward(30000);
      await expect(strangers).toContainText('does not ask, so this alone does not show that it stopped');
      expect(readings).toBe(2);
      // A reading that is never answered is given up after ten seconds; the sessions last read stay under the failure,
      // and the notices that only an age can justify go.
      settings = null;
      await page.clock.fastForward(30000);
      await expect.poll(() => readings).toBe(3);
      await page.clock.fastForward(5000);
      await settled();
      await expect(strangers).not.toContainText('A later reading');
      await page.clock.fastForward(5000);
      await expect(strangers.locator('p').first()).toContainText('A later reading');
      await expect(strangers).toContainText('failed: The reading failed.');
      await expect(strangers.locator('summary')).toHaveText(names);
      await expect(strangers).not.toContainText('does not ask');
      expect(readings).toBe(3);
      // A refusal newer than the last request shows the loop alive, so the quiet line goes.
      settings = { peer_request: asked(900), peer_refusal: refused(20) };
      await page.clock.fastForward(30000);
      await expect(strangers).toContainText('refused one of its workers');
      await expect(strangers).toContainText('Update the peer');
      await expect(strangers).not.toContainText('last asked');
      await expect(strangers).not.toContainText('A later reading');
      expect(readings).toBe(4);
      // A hidden page reads nothing, and reads at once when it is shown again.
      const hide = (hidden: boolean) => page.evaluate(value => { Object.defineProperty(document, 'hidden', { configurable: true, get: () => value }); document.dispatchEvent(new Event('visibilitychange')); }, hidden);
      await hide(true);
      await page.clock.fastForward(60000);
      await settled();
      expect(readings).toBe(4);
      await hide(false);
      await expect.poll(() => readings).toBe(5);
      await strangers.locator('summary').first().click();
      await expect(strangers).toContainText('No workspace session is registered');
      await shot(page, info, `unreached-${width}`);
      await row('local').click();
      // Closing the machine ends its readings.
      await page.clock.fastForward(90000);
      await settled();
      expect(readings).toBe(5);
      const refreshed = { ...laptop, agents: { codex, opencode: { ...opencode, free: true } } };
      write('worker-peers.json', { laptop: refreshed, server });
      write('worker-runs.json', [{ ...run, test: false }]);
      await nextPoll(page);
      const reported = (await f.state()).journal.tasks.find(t => t.id === task)!.reports.at(-1)!;
      await expect(code.locator('time')).toHaveAttribute('datetime', reported.recorded_at);
      await expect(code).toContainText(reported.id);
      await expect(code).toContainText('Last report · ');
      await expect(code).not.toContainText('Automatic');
      await expect(starts('laptop', 'OpenCode')).toBeVisible();
      await expect(cell('laptop', 'opencode')).toContainText('enables Go only with verified credit');
      // The controller registered this peer start, so the report is marked as automatic.
      const ledger = new DatabaseSync(join(f.store, 'worker-resume.sqlite'), { timeout: 10000 });
      ledger.exec("CREATE TABLE IF NOT EXISTS peer_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, host TEXT NOT NULL, expected TEXT NOT NULL, generation INTEGER NOT NULL, reserved_at INTEGER NOT NULL, agent TEXT, state TEXT NOT NULL CHECK(state IN ('reserved','registered','finished'))) STRICT;");
      ledger.prepare("INSERT INTO peer_starts VALUES(?, ?, 'laptop', '{}', 1, 1, 'codex', 'finished')").run(session, task);
      ledger.close();
      await nextPoll(page);
      await expect(code).toContainText(' · Automatic', { timeout: 15000 });
      write('worker-peers.json', { laptop: { ...refreshed, agents: { ...refreshed.agents, agy: { ...missing, missing_cli_at: Date.now() } } }, server });
      await nextPoll(page);
      await expect(row('laptop')).toContainText('not found by Overlord');
      await expect(cell('local', 'agy')).toContainText('not installed');
      await f.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'Check peer status', expected: 0 });
      await nextPoll(page);
      await expect(code).toContainText('automatic start unconfirmed');
      write('worker-peers.json', { laptop: { ...refreshed, checked_at: 1 }, server });
      await nextPoll(page);
      await expect(row('laptop')).toContainText('last checked', { timeout: 15000 });
      await expect(row('laptop').locator('.start')).toHaveCount(0);
      write('worker-peers.json', { server });
      await nextPoll(page);
      await expect(row('laptop')).toContainText('never checked');
      write('worker-runs.json', [{ ...run, host: 'local', test: false }]);
      const cleared = new DatabaseSync(join(f.store, 'worker-resume.sqlite'), { timeout: 10000 });
      cleared.exec('DELETE FROM peer_starts');
      cleared.close();
      await nextPoll(page);
      await expect(cell('local', 'codex').locator('time')).toHaveAttribute('datetime', reported.recorded_at, { timeout: 15000 });
      await expect(cell('local', 'codex')).toContainText('Start unknown');
      await expect(code).toHaveCount(0);
      await row('local').click();
      expect(await page.locator('#RailPanel').evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
      await cell('local', 'codex').getByRole('button', { name: 'Check the install guide' }).click();
      await expect(page.locator('.capacity')).toBeHidden();
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toBeVisible();

      await page.goto(`${f.origin}/agent-company/design/?only=capacity&capture=1`);
      await expect(row('travel-laptop').first()).toContainText('Unavailable');
      await shot(page, info, `atlas-capacity-${width}`);
    } finally { await f.close(); await page.close(); }
  });

  if (width === 390) test('Capacity shows what each host read about itself on a phone', async ({ browser }, info) => {
    const page = await browser.newPage(screen);
    const f = new Fixture();
    try {
      await f.start();
      const now = Date.now();
      const ready = { profile: 'recognized', observer: true, configured: true, quota: { positive: true, updated_at: now, reset_at: null } };
      const fixed = { observed_at: now, mobility: 'fixed', intent: 'absent' };
      // The laptop is declared a server and is charging on AC; it still moves. The guest's chassis says nothing.
      const laptop = { observed_at: now, mobility: 'portable', power: 'ac', charging: true, intent: 'applied', server: true };
      const guest = { observed_at: now - 3_600_000, mobility: 'unknown', intent: 'ignored' };
      writeFileSync(join(f.store, 'worker-local.json'), JSON.stringify([{ host: 'desk', checked_at: now, agents: { codex: ready }, machine: fixed }, ['laptop', 'guest', 'older']]));
      writeFileSync(join(f.store, 'worker-peers.json'), JSON.stringify({
        laptop: { host: 'laptop', checked_at: now, agents: { codex: ready }, machine: laptop },
        guest: { host: 'guest', checked_at: now, agents: { codex: ready }, machine: guest },
        older: { host: 'older', checked_at: now, agents: { codex: ready } },
      }));
      await f.connect(page);
      await page.getByRole('button', { name: 'Capacity', exact: true }).click();
      const details = (host: string) => page.locator(`[data-machine="${host}"]`);
      const open = (host: string) => details(host).locator('summary').first().tap();
      await open('laptop');
      await expect(details('laptop')).toContainText('Can move · On AC, charging · Server (declared) · Observed');
      await open('desk');
      await expect(details('desk')).toContainText('Stays in place · Runs this workspace (observed)');
      await open('guest');
      await expect(details('guest')).toContainText('Mobility unknown · Declaration ignored (other host or unreadable) · Stale, observed');
      await shot(page, info, `machine-facts-${width}`);
      // A peer whose version reports no facts says so instead of showing nothing.
      await open('older');
      await expect(details('older')).toContainText('Host facts not reported');
      // Each fact expires alone and without another write: first the failed start, then the whole survey.
      const survey = (checked_at: number, missing_cli_at: number) => writeFileSync(join(f.store, 'worker-peers.json'), JSON.stringify({
        laptop: { host: 'laptop', checked_at, agents: { codex: ready, agy: { profile: 'missing', observer: false, configured: false, quota: null, missing_cli_at } } },
      }));
      const nearExpiry = () => Date.now() - 1_193_000, row = details('laptop').locator('summary').first();
      survey(Date.now(), nearExpiry());
      await expect(row).toContainText('not found by Overlord');
      await expect(row).not.toContainText('not found by Overlord', { timeout: 15000 });
      await expect(details('laptop').locator('[data-cli=agy]')).toContainText('not installed');
      await expect(row.getByTitle('Codex can start')).toBeVisible();
      survey(nearExpiry(), 1);
      expect((await f.state()).seat!.machines!.find(m => m.host === 'laptop')!.fresh).toBe(true);
      await expect(row).toContainText('last checked', { timeout: 15000 });
    } finally { await f.close(); await page.close(); }
  });
}

test('local usage without a quota connection on a phone', async ({ page }, info) => {
  const width = 390;
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await page.setViewportSize({ width, height: 844 });
    await f.start();
    let requests = 0;
    page.on('request', r => { if (r.url().includes('/api/usage?')) requests++; });
    await f.connect(page);
    await f.say(page);
    await f.enroll();
    // An enrolled standby that never binds counts by its work grant, not as main.
    await f.apply('commander', { operation: 'grant', session: 'fixture-claude', scope: { kind: 'company' }, capabilities: ['work'], source: (await f.state()).comments[0].source, reason: 'Fixture standby work.' });
    const project = join(f.directory, 'claude/projects/demo');
    const sessionId = 'test-fixture-claude';
    const child = join(project, sessionId, 'subagents');
    mkdirSync(child, { recursive: true });
    const now = Date.now();
    const record = (id: string, at: number) => JSON.stringify({
      sessionId, timestamp: new Date(at).toISOString(), type: 'assistant', requestId: id,
      message: { id, model: 'example', content: 'never render', usage: {
        input_tokens: 20, cache_read_input_tokens: 300, cache_creation_input_tokens: 4, output_tokens: 8
      } }
    }) + '\n';
    writeFileSync(join(project, sessionId + '.jsonl'), record('old', now - 7200000) + record('recent', now));
    writeFileSync(join(child, 'agent-a.jsonl'), record('child', now));
    const codex = join(f.directory, 'codex');
    mkdirSync(codex, { recursive: true });
    const threads = new DatabaseSync(join(codex, 'state_5.sqlite'));
    threads.exec('CREATE TABLE threads(id, rollout_path); CREATE TABLE thread_spawn_edges(parent_thread_id, child_thread_id)');
    const path = join(codex, 'rollout.jsonl');
    threads.prepare('INSERT INTO threads VALUES (?,?)').run('test-fixture-codex', path);
    threads.close();
    const usage = { input_tokens: 100, cached_input_tokens: 60, output_tokens: 7 };
    writeFileSync(path, [
      { type: 'session_meta', payload: { id: 'test-fixture-codex', model_provider: 'openai' } },
      { type: 'turn_context', payload: { model: 'demo' } },
      { type: 'event_msg', timestamp: new Date(now).toISOString(), payload: { type: 'token_count', info: { total_token_usage: usage } } }
    ].map(v => JSON.stringify(v) + '\n').join(''));
    const session = 'fixture-codex';
    async function accept(title: string, product: string, commit: string, observation: string) {
      const task = (await f.apply(session, { operation: 'open', title, body: 'Read it.', requirements: 'Find a page.', session, consumer: 'commander' })).result.object;
      const basis = async () => (await f.thread(task)).basis.task!.expected;
      const take = await f.apply(session, { operation: 'take', task, expected: await basis() });
      const evidence = [{ reference: 'ac:product:' + product, observation: 'Counterexample: No result.\nRuled out by ' + observation }];
      const reported = await f.apply(session, { operation: 'report', task, expected: await basis(), sortie: take.result.key, summary: 'Checked.', commit, gate: { status: 'pass', observation: 'Tested' }, evidence: [{ reference: 'guide', observation: 'Found the page.' }] });
      const report = reported.result.key;
      await f.apply('commander', { operation: 'assess', task, expected: await basis(), report, verdict: 'accept', summary: 'Result inspected.', evidence });
      return { task, report, commit, receipt: JSON.stringify(evidence[0]) };
    }
    const search = await accept('Search the guide', 'guide-search', 'a'.repeat(40), 'opening the page.');
    const bookmark = await accept('Save the page', 'bookmark', 'b'.repeat(40), 'reopening the bookmark.');
    await page.goto(f.origin + '/agent-company/');
    await page.getByRole('button', { name: 'Capacity', exact: true }).click();
    const summary = page.getByText('AC usage & weekly change', { exact: true });
    await expect(summary).toBeVisible();
    expect(requests).toBe(0);
    const response = page.waitForResponse(r => r.url().endsWith('usage?hours=24'));
    await summary.click();
    expect(await (await response).text()).not.toContain('never render');
    const panel = page.getByRole('region', { name: 'Usage breakdown' });
    await expect(panel).toContainText('≥ 143 observed tokens');
    await panel.getByText(/2 accepted/).click();
    await expect(panel).toContainText('Tokens per change unavailable');
    const totals = panel.locator('.total');
    await expect(panel).toContainText('Local AC sessions only.');
    await expect(panel).toContainText('Remote usage unobserved.');
    await expect(panel).toContainText('Cache read 300');
    await expect(panel).toContainText('Input including writes 40');
    await expect(panel).toContainText('Missing fields');
    await expect(panel).toContainText('codex · 1 source · 0 unavailable · 0 incomplete reads');
    await expect(panel).toContainText('No weekly readings');
    await expect(totals).toHaveText(['main≥ 47', 'worker32', 'subagent32', 'unknown32']);
    await expect(panel).toContainText('Of worker 32');
    await expect(panel).toContainText('claude · anthropic / example · of worker');
    await totals.nth(0).scrollIntoViewIfNeeded();
    await shot(page, info, 'roles-' + width);
    await f.stop();
    const journal = new DatabaseSync(join(f.store, 'journal.sqlite3'));
    journal.exec('CREATE TABLE IF NOT EXISTS landing_progress(task,report,status,review_commit,review_receipt)');
    const install = journal.prepare('INSERT INTO landing_progress(task,report,status,review_commit,review_receipt) VALUES (?,?,?,?,?)');
    for (const { task, report, commit, receipt } of [search, bookmark]) install.run(task, report, 'done', commit, receipt);
    journal.close();
    const db = new DatabaseSync(join(f.store, 'usage.sqlite3'));
    db.exec("INSERT INTO accounts VALUES (1,'codex','private')");
    const insert = db.prepare('INSERT INTO samples VALUES (?,?,?,?,?)');
    for (const [age, used] of [[90000, 48], [10000, 50]]) insert.run('codex', 'private', now - age, now + 3600000, used);
    const localSurvey = { host: 'localbox', checked_at: now, agents: { codex: { profile: 'recognized', observer: true, configured: true,
      quota: { positive: true, updated_at: now - 7200000, reset_at: now + 3600000 } } } };
    writeFileSync(join(f.store, 'worker-local.json'), JSON.stringify([localSurvey, ['peerbox']]));
    const peerSurvey = { host: 'peerbox', checked_at: now - 1000, agents: { claude: { profile: 'recognized', observer: true, configured: true,
      quota: { positive: false, updated_at: now - 1000, reset_at: now + 3600000 } } } };
    writeFileSync(join(f.store, 'worker-peers.json'), JSON.stringify({ peerbox: peerSurvey }));
    await f.restart();
    const hour = panel.getByRole('button', { name: '1h', exact: true });
    db.exec('BEGIN IMMEDIATE');
    await hour.click();
    await expect(panel.getByText(/Refresh blocked/)).toBeInViewport();
    await expect(panel).toContainText('≥ 111 observed tokens');
    await expect(panel).toContainText('Of worker ≥ 32');
    const rows = panel.locator('.device');
    await expect(rows).toHaveCount(2);
    await expect(rows.filter({ hasText: 'localbox · this machine' })).toContainText('≥ 111 observed tokens');
    await expect(rows.filter({ hasText: 'peerbox' })).toContainText('— tokens unobserved');
    await expect(panel).toContainText('claude · At limit');
    db.exec('ROLLBACK');
    // Hold the provider read until the old request owns the usage writer.
    const provider = new DatabaseSync(join(codex, 'state_5.sqlite'));
    provider.exec('BEGIN EXCLUSIVE');
    const late = Promise.withResolvers<void>();
    await page.route('**/api/usage?hours=24', async route => {
      const response = await route.fetch();
      await late.promise;
      await route.fulfill({ response });
    });
    try {
      await panel.getByRole('button', { name: '24h', exact: true }).click();
      await expect.poll(() => {
        try { db.exec('BEGIN IMMEDIATE; ROLLBACK'); return false; }
        catch (error) { if ((error as { errcode?: number }).errcode === 5) return true; throw error; }
      }).toBe(true);
      const requested = page.waitForRequest(r => r.url().endsWith('usage?hours=1'));
      await hour.click();
      await requested;
    } finally {
      provider.close();
      db.close();
    }
    await expect(hour).toHaveAttribute('aria-pressed', 'true');
    await expect(panel).toContainText('111 observed tokens');
    late.resolve();
    await page.unrouteAll({ behavior: 'wait' });
    await expect(panel).not.toContainText('Refresh blocked');
    await expect(panel).toContainText('111 observed tokens');
    await expect(panel).toContainText('50% · +2 pp');
    await expect(panel).toContainText('codex · Expired');
    await expect(panel).toContainText('before this period');
    await panel.getByText(/2 accepted/).click();
    await expect(panel).toContainText('2 consumer-named product outcomes');
    await expect(panel).toContainText('≥ 55.5 observed tokens per verified change');
    await expect(panel.getByRole('link', { name: 'Search the guide' })).toHaveAttribute('href', new RegExp(search.task + '$'));
    await expect(panel).not.toContainText('private');
    expect(await panel.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await shot(page, info, 'usage-' + width);
    await panel.getByText('Local coverage').scrollIntoViewIfNeeded();
    await expect(panel.getByText(/50%/)).toBeInViewport();
    await shot(page, info, 'weekly-' + width);
    const key = readFileSync(join(f.store, 'credentials/fixture-claude.key'), 'utf8').trim();
    const denied = await page.request.get(f.origin + '/agent-company/api/usage?hours=24', { headers: { Authorization: 'Bearer ' + key } });
    expect(denied.status()).toBe(403);
    await panel.getByRole('link', { name: 'Search the guide' }).click();
    await expect(page.getByText('Ruled out by opening the page.', { exact: false })).toBeVisible();
  } finally { await f.close(); }
});
