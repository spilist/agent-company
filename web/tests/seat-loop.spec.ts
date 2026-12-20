import { DatabaseSync } from 'node:sqlite';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shot } from './comment-fixture.ts';
import { expect, test, type Page } from '@playwright/test';
import { Fixture, nextPoll, pauseClock } from './workspace-fixture.ts';

const seatForm = (page: Page) => page.locator('form', { has: page.getByRole('button', { name: 'Save seat loop' }) });

async function openSettings(page: Page) {
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Seat loop' })).toBeVisible();
}

function seatHead(page: Page) {
  return page.locator('h3', { hasText: 'Seat loop' }).locator('xpath=following-sibling::p[1]');
}

test('commander turns the seat loop on with a skip list, then off again', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.connect(page);
    await openSettings(page);
    const form = seatForm(page);
    // Initially off (nothing stored means off).
    await expect(seatHead(page)).toContainText(/^Off/);
    await form.getByLabel('On', { exact: true }).check();
    await form.getByLabel('Skip CLIs (comma separated)').fill('muse');
    await form.getByLabel('Reason').fill('Browser fixture');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    const state = await fixture.state();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 1 });
    // Off again, against the version just written.
    await form.getByLabel('On', { exact: true }).uncheck();
    await form.getByLabel('Skip CLIs (comma separated)').fill('');
    await form.getByLabel('Reason').fill('Browser fixture off');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/^Off/);
    const off = await fixture.state();
    expect(off.seat).toMatchObject({ enabled: false, version: 2 });
  } finally {
    await fixture.close();
  }
});


test('an untouched seat form follows another writer but an older edit cannot replace their change', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await pauseClock(page);
    await fixture.connect(page);
    await openSettings(page);
    // The writer updates behind the form's back before the edit.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From elsewhere', expected: 0 });
    await nextPoll(page);
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    const form = seatForm(page);
    await expect(form.getByLabel('On', { exact: true })).toBeChecked();
    await form.getByLabel('Reason').fill('On top of latest');
    const save = form.getByRole('button', { name: 'Save seat loop' });
    const saved = page.waitForResponse('**/api/commands');
    await save.click();
    expect((await saved).ok()).toBe(true);
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    expect((await fixture.state()).seat).toMatchObject({ enabled: true, skip: ['muse'], version: 2 });

    // This time the other writer acts after the local edit.
    await page.reload();
    await openSettings(page);
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    await form.getByLabel('On', { exact: true }).uncheck();
    await form.getByLabel('Reason').fill('Turn it off from here');
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['codex'], reason: 'From phone', expected: 2 });
    await nextPoll(page);
    await expect(seatHead(page)).toContainText(/On, skipping codex/);
    const refused = page.waitForResponse('**/api/commands');
    // The refusal must reveal a further update without a polling tick.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['claude'], reason: 'Second update', expected: 3 });
    await save.click();
    const response = await refused;
    expect(response.request().postDataJSON().command).toMatchObject({ operation: 'seat_loop', expected: 2, enabled: false });
    expect(response.status()).toBe(409);
    await expect(page.getByText(/Seat loop changed since this page loaded/)).toBeVisible();
    await expect(seatHead(page)).toContainText(/On, skipping claude/);
    expect((await fixture.state()).seat).toMatchObject({ enabled: true, skip: ['claude'], version: 4 });
  } finally {
    await fixture.close();
  }
});

test('an idle tab loaded while On keeps Off after editing only the skip list', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'On first', expected: 0 });
    await fixture.connect(page);
    await openSettings(page);
    await expect(seatHead(page)).toContainText(/^On/);
    // Another device turns it off; this tab receives the new state.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: false, skip: [], reason: 'Off from phone', expected: 1 });
    await expect(seatHead(page)).toContainText(/^Off/, { timeout: 15000 });
    const form = seatForm(page);
    await expect(form.getByLabel('On', { exact: true })).not.toBeChecked();
    await form.getByLabel('Skip CLIs (comma separated)').fill('muse');
    await form.getByLabel('Reason').fill('Only wanted to skip muse');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/^Off, skipping muse/);
    const state = await fixture.state();
    expect(state.seat).toMatchObject({ enabled: false, skip: ['muse'], version: 3 });
  } finally {
    await fixture.close();
  }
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
      const toggle = page.getByRole('button', { name: 'Machines', exact: true });
      const table = page.getByRole('table', { name: 'Machines and CLIs' });
      await expect(table).toBeHidden();
      await expect(toggle).toBeInViewport();
      await toggle.click();
      const cell = (name: string) => table.getByRole('button', { name: new RegExp('^' + name + ',') });
      const code = cell('laptop Codex');
      const other = cell('laptop OpenCode');
      const local = cell('local Codex');
      const detail = page.getByRole('region', { name: 'CLI details' });
      // A peer has no remote-only verdict: it reads the same Auto label as this machine.
      await expect(code).toHaveAccessibleName(/Ready, Test only, Auto off$/, { timeout: 15000 });
      await expect(code).toHaveText('Ready');
      await expect(table.getByRole('columnheader').first()).toHaveText('Auto off');
      await expect(other).toHaveText('Config');
      await expect(other).toHaveAttribute('title', 'Upgrade older workers and set the free-first OpenCode model pair on this machine.');
      await expect(cell('server Codex')).toHaveText('Ready');
      await expect(cell('server OpenCode')).toHaveText('Missing');
      await expect(cell('local Claude')).toHaveText('At limit');
      await expect(cell('local agy')).toHaveText('Missing');
      await expect(table.getByRole('row', { name: /^OpenCode/ }).locator('td').first()).toBeEmpty();
      const mark = table.locator('th .agent-chip.go .mark');
      await expect(mark).toBeVisible();
      await mark.evaluate(async el => {
        const mask = getComputedStyle(el).maskImage;
        const image = new Image();
        image.src = mask.slice(5, -2);
        await image.decode();
      });
      const help = table.getByRole('button', { name: /About readiness/ });
      await help.press('Enter');
      const about = page.getByRole('region', { name: 'About readiness' });
      await expect(about).toContainText('Dates show the last report');
      await expect(about).toContainText('↻ marks a report from an automatic start.');
      await expect(about).toContainText("A peer's timer is not observed, so a peer never shows Auto in use; there Auto unconfirmed means no current evidence, not a failure.");
      await shot(page, info, `help-${width}`);
      await help.press('Enter');
      await expect(page.getByRole('region', { name: 'About readiness' })).toHaveCount(0);
      await other.click();
      await expect(detail).toContainText('set the free-first OpenCode model pair');
      await shot(page, info, `no-pair-${width}`);
      await cell('local Claude').click();
      await expect(detail).toContainText('usage limit');
      await shot(page, info, `limit-${width}`);
      await cell('server OpenCode').click();
      await expect(detail).toContainText('on its PATH, nor through the login shell');
      await shot(page, info, `missing-${width}`);
      await cell('server Codex').click();
      await expect(detail).toContainText("It starts without a usage reading because that machine's allowlist names the profile's account.");
      await expect(detail).toContainText('Profile og · provider gate bills it, so ac cannot read its usage');
      await shot(page, info, `profile-${width}`);
      await expect(cell('server Claude')).toHaveText('No data');
      await expect(cell('laptop Muse')).toHaveAttribute('title', /^That machine has muse profiles, or a config\.toml that cannot be read, and ac is told none\. Set AC_WORKER_PROFILE_MUSE /);
      await expect(cell('laptop Muse')).toHaveText('Profile?');
      await expect(cell('laptop Claude')).toHaveText('Key?');
      await expect(cell('laptop Claude')).toHaveAttribute('title', /ac vault of that machine\. There, import a \.env that sets its variable with: ac vault import ac worker-claude\./);
      await expect(cell('server Muse')).toHaveText('Profile?');
      await expect(cell('server Muse')).toHaveAttribute('title', /uses an authentication method other than env_key, or another provider, endpoint or credential setting ac cannot bind to an account\. Nothing starts\./);
      await cell('server Muse').click();
      await expect(detail).toContainText('uses an authentication method other than env_key');
      await expect(detail).toContainText('Profile?');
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
      await table.getByRole('columnheader').getByRole('button', { name: /^local / }).click();
      await expect(page.getByRole('region', { name: 'Machine details' })).toContainText('Missing from PATH and login shell · agy');
      const strangers = page.getByLabel('Sessions ac cannot reach');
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
      await shot(page, info, `host-${width}`);
      await code.click();
      // Leaving the machine's heading ends its readings.
      await page.clock.fastForward(90000);
      await settled();
      expect(readings).toBe(5);
      await expect(detail).toContainText('laptop · Codex · Ready');
      await expect(detail.locator('.meta')).toContainText('Auto off');
      await expect(detail.getByText(/Test ·/)).toBeVisible();
      await expect(detail).toContainText('Check the install guide');
      await shot(page, info, `ready-${width}`);
      await code.click();
      const refreshed = { ...laptop, agents: { codex, opencode: { ...opencode, free: true } } };
      write('worker-peers.json', { laptop: refreshed, server });
      write('worker-runs.json', [{ ...run, test: false }]);
      const reported = (await f.state()).journal.tasks.find(t => t.id === task)!.reports.at(-1)!.recorded_at;
      await nextPoll(page);
      await expect(code.locator('time')).toHaveAttribute('datetime', reported);
      await expect(code.locator('time')).toBeInViewport();
      await expect(code.locator('time')).toHaveText(/^\d+\/\d+$/);
      await expect(code).toHaveAccessibleName(/^laptop Codex, Ready, Last report [^·]+, Auto off$/);
      // The controller registered this peer start, so the report is marked as automatic.
      const ledger = new DatabaseSync(join(f.store, 'worker-resume.sqlite'), { timeout: 10000 });
      ledger.exec("CREATE TABLE IF NOT EXISTS peer_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, host TEXT NOT NULL, expected TEXT NOT NULL, generation INTEGER NOT NULL, reserved_at INTEGER NOT NULL, agent TEXT, state TEXT NOT NULL CHECK(state IN ('reserved','registered','finished'))) STRICT;");
      ledger.prepare("INSERT INTO peer_starts VALUES(?, ?, 'laptop', '{}', 1, 1, 'codex', 'finished')").run(session, task);
      ledger.close();
      await nextPoll(page);
      await expect(code).toHaveAccessibleName(/ · Automatic, Auto off$/, { timeout: 15000 });
      await expect(code.locator('time')).toHaveText(/^↻\d+\/\d+$/);
      await expect(other).toHaveAccessibleName(/Ready/);
      await other.click();
      await expect(detail).toContainText('Eligible for a free start.');
      await expect(detail).toContainText('enables Go only with verified credit');
      await shot(page, info, `free-ready-${width}`);
      await other.click();
      await expect(table.locator('time')).toHaveCount(1);
      expect(await table.evaluate(el => el.getBoundingClientRect().right <= innerWidth && el.parentElement!.scrollWidth <= el.parentElement!.clientWidth)).toBe(true);
      await page.mouse.move(0, 0);
      await shot(page, info, `machines-${width}`);
      const reportMissingCli = (checked_at: number, missing_cli_at: number) => write('worker-peers.json', {
        laptop: { ...refreshed, checked_at, agents: { ...refreshed.agents, agy: { ...missing, missing_cli_at } } }, server
      });
      // Age one fact at a time. A simultaneous expiry can hide a missing cache dependency.
      const phone = width === 390;
      const nearExpiry = () => Date.now() - 1_193_000;
      reportMissingCli(checked_at, phone ? nearExpiry() : Date.now());
      await nextPoll(page);
      const problem = cell('laptop agy');
      await expect(problem).toHaveText('CLI error');
      await expect(cell('local agy')).toHaveText('Missing');
      const sizes = await table.locator('tbody tr').evaluateAll(rows => rows.map(row => row.getBoundingClientRect().height));
      expect(new Set(sizes).size).toBe(1);
      if (phone) {
        expect(await table.getByRole('button').evaluateAll(buttons => buttons.every(button => {
          const box = button.getBoundingClientRect();
          return box.width >= 44 && box.height >= 44;
        }))).toBe(true);
        await problem.tap();
      } else await problem.click();
      await expect(detail).toContainText('laptop · agy · CLI error');
      await expect(detail).toContainText('The service could not find agy');
      await expect(code).toHaveAccessibleName(/Ready/);
      await shot(page, info, `missing-cli-${width}`);
      if (phone) {
        await expect(problem).toHaveText('Missing', { timeout: 15000 });
        await expect(detail).toContainText('laptop · agy · Missing');
        reportMissingCli(Date.now(), Date.now());
      } else reportMissingCli(nearExpiry(), 1);
      await f.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'Check peer status', expected: 0 });
      await nextPoll(page);
      if (phone) await expect(problem).toHaveAttribute('aria-pressed', 'true');
      else await expect(problem).toHaveText('Missing');
      await code.click();
      await expect(code).toHaveAccessibleName(/Ready, Last report .* · Automatic, Auto unconfirmed$/);
      await expect(detail.locator('.meta')).toContainText('Auto unconfirmed');
      await shot(page, info, `peer-auto-${width}`);
      if (phone) {
        reportMissingCli(1, Date.now());
        await nextPoll(page);
      }
      await expect(code).toHaveAccessibleName(/^laptop Codex, Stale,/, { timeout: 15000 });
      await expect(detail).toContainText('laptop · Codex · Stale');
      await shot(page, info, `stale-${width}`);
      await expect(code.locator('time')).toHaveAttribute('datetime', reported);
      await expect(other).toHaveCount(0);
      write('worker-peers.json', { server });
      await nextPoll(page);
      await expect(table.getByRole('button', { name: 'laptop No reading' })).toBeVisible();
      await expect(code.locator('time')).toHaveAttribute('datetime', reported);
      await expect(detail).toContainText('No current CLI check');
      await shot(page, info, `no-reading-report-${width}`);
      // Moving the run to this machine drops the peer start it no longer matches.
      const cleared = new DatabaseSync(join(f.store, 'worker-resume.sqlite'), { timeout: 10000 });
      cleared.exec('DELETE FROM peer_starts');
      cleared.close();
      write('worker-runs.json', [{ ...run, host: 'local', test: false }]);
      await nextPoll(page);
      await expect(local.locator('time')).toHaveAttribute('datetime', reported, { timeout: 15000 });
      await expect(code).toHaveCount(0);
      await local.click();
      await expect(detail.getByText(/Last report/)).toBeVisible();
      await expect(detail).toContainText('Start unknown');
      await shot(page, info, `report-${width}`);
      await detail.getByRole('button', { name: 'Check the install guide' }).click();
      await expect(table).toBeHidden();
      await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toBeVisible();

      await page.goto(`${f.origin}/agent-company/design/?only=machines&capture=1`);
      await cell('laptop Codex').click();
      await expect(detail).toContainText('The service could not find codex');
      await shot(page, info, `atlas-machines-${width}`);
    } finally { await f.close(); await page.close(); }
  });

  if (width === 390) test('Machines separates known peers from missing CLIs on a phone', async ({ browser }, info) => {
    const page = await browser.newPage(screen);
    const f = new Fixture();
    try {
      await f.start();
      const checked_at = Date.now();
      const ready = { profile: 'recognized', observer: true, configured: true, quota: { positive: true, updated_at: checked_at, reset_at: null } };
      const missing = { profile: 'missing', observer: false, configured: false, quota: null };
      const agents = { codex: ready, claude: ready, agy: missing, opencode: missing, muse: { ...missing, profile: 'own' } };
      writeFileSync(join(f.store, 'worker-local.json'), JSON.stringify([{ host: 'dev-workstation', checked_at, agents }, ['desk', 'team-macbookpro']]));
      await page.route('**/vendor/inconsolata-3.5.1/*.woff2', route => route.fulfill({
        path: join('../vendor/overlord/web', new URL(route.request().url()).pathname),
      }));
      await page.route('**/api/state', async route => {
        const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
        await route.fulfill({ response, json: { ...await response.json(), overlord: f.origin } });
      });
      await page.clock.install();
      await f.connect(page);
      await page.getByRole('button', { name: 'Machines', exact: true }).click();
      const panel = page.locator('.machines');
      await expect(panel.getByText('Ready', { exact: true })).toHaveCount(2);
      await expect(panel.getByText('No reading', { exact: true })).toHaveCount(2);
      await expect(panel.getByRole('button', { name: /, Missing,/ })).toHaveCount(2);
      const ownCell = panel.getByRole('button', { name: /Muse, Profile\?/ }).first();
      await expect(ownCell).toContainText('Profile?');
      await expect(ownCell).toHaveAttribute('title', /overridden in config\.toml by a profile, provider, endpoint, login or workspace setting/);
      await ownCell.tap();
      await expect(panel).toContainText("cannot verify it as its own login");
      await expect.poll(() => page.evaluate(() => Array.from(document.fonts).filter(face => face.family.includes('Inconsolata') && face.status === 'loaded').length)).toBe(2);
      await shot(page, info, `no-reading-${width}`);
      const peer = panel.getByRole('button', { name: 'team-macbookpro No reading' });
      await peer.tap();
      await expect(panel).toContainText('no CLI survey');
      await shot(page, info, `peer-${width}`);
      const survey = async (value: string) => {
        writeFileSync(join(f.store, 'worker-peers.json'), value);
        await nextPoll(page);
      };
      const reading = JSON.stringify({ 'team-macbookpro': { host: 'team-macbookpro', checked_at, agents } });
      await peer.press('Shift+Tab');
      await page.keyboard.press('Tab');
      await expect(peer).toBeFocused();
      await survey(reading);
      await expect(panel.getByText('Ready', { exact: true })).toHaveCount(4);
      await expect(panel).not.toContainText('no CLI survey');
      expect(await panel.locator('button').evaluateAll(buttons => buttons.every(el => el.scrollWidth <= el.clientWidth))).toBe(true);
      await shot(page, info, `peer-arrived-${width}`);
      const heading = panel.getByRole('button', { name: /^team-macbookpro Checked/ });
      await expect(heading).toBeFocused({ timeout: 1500 });
      await survey('{}');
      await expect(peer).toBeFocused();
      await page.keyboard.press('Shift+Tab');
      const desk = panel.getByRole('button', { name: 'desk No reading' });
      await expect(desk).toBeFocused();
      await survey(reading);
      await expect(heading).toBeVisible();
      await expect(desk).toBeFocused();
    } finally { await f.closeRouted(page); await page.close(); }
  });

  if (width === 390) test('Machines shows what each host read about itself on a phone', async ({ browser }, info) => {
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
      await page.getByRole('button', { name: 'Machines', exact: true }).click();
      const panel = page.locator('.machines');
      const details = page.getByRole('region', { name: 'Machine details' });
      const open = async (host: string) => {
        const heading = panel.getByRole('button', { name: new RegExp(`^${host} Checked`) });
        await heading.tap();
      };
      await open('laptop');
      await expect(details).toContainText('Can move · On AC, charging · Server (declared)');
      await expect(details).toContainText('Observed');
      await shot(page, info, `machine-facts-${width}`);
      await open('desk');
      await expect(details).toContainText('Stays in place · Runs this workspace (observed)');
      await shot(page, info, `machine-facts-local-${width}`);
      await open('guest');
      await expect(details).toContainText('Mobility unknown · Declaration ignored (other host or unreadable)');
      await expect(details).toContainText('Stale, observed');
      await shot(page, info, `machine-facts-stale-${width}`);
      // A peer whose version reports no facts says so instead of showing nothing.
      await open('older');
      await expect(details).toContainText('Host facts not reported');
      await expect(details).not.toContainText('Observed');
      expect(await panel.locator('button').evaluateAll(buttons => buttons.every(el => el.scrollWidth <= el.clientWidth))).toBe(true);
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
    await page.getByRole('button', { name: 'Tokens', exact: true }).click();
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

test('omitted and skipped CLIs stay quiet beside other readiness states', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const checked_at = Date.now();
    const ready = { profile: 'recognized', observer: true, configured: true, quota: { positive: true, updated_at: checked_at, reset_at: null } };
    const agents = {
      pi: { profile: 'missing', observer: false, configured: false, off: true, quota: null },
      codex: ready,
      claude: { profile: 'unverified', observer: false, configured: false, off: false, quota: null },
      opencode: { ...ready, free: true, quota: { positive: false, updated_at: checked_at, reset_at: null } },
      agy: ready,
    };
    writeFileSync(join(f.store, 'worker-local.json'), JSON.stringify([{ host: 'dev', checked_at, agents }, ['peer', 'limit', 'unknown']]));
    writeFileSync(join(f.store, 'worker-peers.json'), JSON.stringify({
      peer: { host: 'peer', checked_at, agents: {
        pi: { profile: 'missing', observer: false, configured: false, off: true, quota: null },
        codex: { profile: 'unverified', observer: false, configured: null, quota: null },
        claude: { profile: 'recognized', observer: true, configured: true, off: false, quota: null },
      } },
      limit: { host: 'limit', checked_at, agents: {
        claude: { ...ready, quota: { positive: false, updated_at: checked_at, reset_at: null } },
      } },
      unknown: { host: 'unknown', checked_at, agents: {
        claude: { ...ready, quota: null },
      } },
    }));
    await f.connect(page);
    await f.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse@dev', 'agy@dev', 'opencode@peer'], reason: 'Fixture', expected: 0 });
    await page.getByRole('button', { name: 'Machines', exact: true }).click();
    const table = page.getByRole('table', { name: 'Machines and CLIs' });
    const cell = (name: string) => table.getByRole('button', { name: new RegExp('^' + name + ',') });
    await expect(cell('dev Pi')).toHaveText('Off');
    await expect(cell('dev Pi')).not.toHaveClass(/warn|ready/);
    await expect(cell('dev Muse')).toHaveText('Skipped');
    await expect(cell('dev Muse')).not.toHaveClass(/warn|ready/);
    await expect(cell('dev agy')).toHaveText('Skipped');
    await expect(cell('dev agy')).not.toHaveClass(/warn|ready/);
    await expect(cell('dev Codex')).toHaveText('Ready');
    await expect(cell('dev Claude')).toHaveText('Login?');
    await expect(cell('dev OpenCode')).toHaveText('Ready');
    await expect(cell('peer Pi')).toHaveText('Off');
    await expect(cell('peer OpenCode')).toHaveText('Skipped');
    await expect(cell('peer OpenCode')).not.toHaveClass(/warn|ready/);
    await expect(cell('peer Codex')).toHaveText('Config');
    await expect(cell('peer Codex')).toHaveAttribute('title', 'Could not read the worker configuration.');
    await expect(cell('peer Claude')).toHaveText('No data');
    await expect(cell('limit Claude')).toHaveText('At limit');
    await expect(cell('unknown Claude')).toHaveText('No data');
    await cell('dev Pi').click();
    const detail = page.getByRole('region', { name: 'CLI details' });
    await expect(detail).toContainText('dev · Pi · Off');
    await expect(detail).toContainText('Not enabled on this machine by its worker configuration or allowlist.');
    await cell('dev Muse').click();
    await expect(detail).toContainText('dev · Muse · Skipped');
    await expect(detail).toContainText('Excluded for this machine or for every machine in Settings → Seat loop.');
    await table.getByRole('button', { name: /^dev Checked/ }).click();
    const machine = page.getByRole('region', { name: 'Machine details' });
    await expect(machine).not.toContainText('Missing from PATH and login shell');
  } finally {
    await f.close();
  }
});
