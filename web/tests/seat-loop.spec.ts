import { writeFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { join } from 'node:path';
import { shot } from './comment-fixture.ts';
import { expect, test, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

async function seatForm(page: Page) {
  return page.locator('form', { has: page.getByRole('button', { name: 'Save seat loop' }) });
}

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
    const form = await seatForm(page);
    // Initially off (nothing stored means off).
    await expect(seatHead(page)).toContainText(/^Off/);
    await form.getByLabel('On', { exact: true }).check();
    await form.getByLabel('Skip CLIs (comma separated)').fill('muse');
    await form.getByLabel('Reason').fill('Browser fixture');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 1 });
    // Off again, against the version just written.
    await form.getByLabel('On', { exact: true }).uncheck();
    await form.getByLabel('Skip CLIs (comma separated)').fill('');
    await form.getByLabel('Reason').fill('Browser fixture off');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/^Off/);
    const off = fixture.show();
    expect(off.seat).toMatchObject({ enabled: false, version: 2 });
  } finally {
    await fixture.close();
  }
});


test('another writer updates the open form and the save applies on top of it', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.connect(page);
    await openSettings(page);
    // The writer updates behind the form's back before the edit.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From elsewhere', expected: 0 });
    await expect(seatHead(page)).toContainText(/On, skipping muse/, { timeout: 15000 });
    const form = await seatForm(page);
    await expect(form.getByLabel('On', { exact: true })).toBeChecked();
    await form.getByLabel('Reason').fill('On top of latest');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 2 });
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
    const form = await seatForm(page);
    await expect(form.getByLabel('On', { exact: true })).not.toBeChecked();
    await form.getByLabel('Skip CLIs (comma separated)').fill('muse');
    await form.getByLabel('Reason').fill('Only wanted to skip muse');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/^Off, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: false, skip: ['muse'], version: 3 });
  } finally {
    await fixture.close();
  }
});

test('an edit started before another writer saves is refused and keeps the other change', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'On first', expected: 0 });
    await fixture.connect(page);
    await openSettings(page);
    await expect(seatHead(page)).toContainText(/^On/);
    const form = await seatForm(page);
    // This tab starts editing: On turns dirty at version 1.
    await form.getByLabel('On', { exact: true }).uncheck();
    await form.getByLabel('Reason').fill('Turn it off from here');
    // Another device saves On with a skip while this tab is dirty.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From phone', expected: 1 });
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    // The save with the stale revision is refused; the other change stands.
    await expect(seatHead(page)).toContainText(/On, skipping muse/, { timeout: 15000 });
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 2 });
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
      const laptop = { host: 'laptop', checked_at, agents: { codex, opencode } };
      const server = { host: 'server', checked_at, agents: { codex, opencode: missing } };
      write('worker-peers.json', { laptop, server });
      await f.connect(page);
      await f.say(page);
      await f.enroll();
      const session = 'fixture-codex';
      const task = (await f.apply(session, { operation: 'open', title: 'Check the install guide', body: 'Read it.', requirements: 'Check prerequisites.', session, consumer: 'commander' })).result.object;
      const basis = () => f.thread(task).basis.task!.expected;
      const take = await f.apply(session, { operation: 'take', task, expected: basis() });
      await f.apply(session, { operation: 'report', task, expected: basis(), sortie: take.result.key, summary: 'Checked.', evidence: [{ reference: 'guide', observation: 'Reviewed.' }] });
      const run = { session, host: 'laptop', agent: 'codex', task, test: true };
      write('worker-runs.json', [run]);
      await page.goto(`${f.origin}/agent-company/`);
      const toggle = page.getByRole('button', { name: 'Machines', exact: true });
      const table = page.getByRole('table', { name: 'Machines and CLIs' });
      await expect(table).toBeHidden();
      await expect(page.getByRole('button', { name: 'Tokens' })).toHaveCount(0);
      await expect(toggle).toBeInViewport();
      await toggle.click();
      const cell = (name: string) => table.getByRole('button', { name: new RegExp('^' + name + ',') });
      const code = cell('laptop Codex');
      const other = cell('laptop OpenCode');
      const local = cell('local Codex');
      const detail = page.getByRole('region', { name: 'CLI details' });
      await expect(code).toHaveAccessibleName(/Ready, Test only/, { timeout: 15000 });
      // A peer has no remote-only verdict: it reads the same Auto label as this machine.
      await expect(code).toHaveAccessibleName(/Test only, Auto off$/, { timeout: 1500 });
      await expect(code.locator('time')).toHaveCount(0);
      await expect(table.getByRole('columnheader').first()).toHaveText('Auto off');
      await expect(other).toHaveText('Config');
      await expect(other).toHaveAttribute('title', 'Upgrade older workers and set the free-first OpenCode model pair on this machine.');
      await expect(cell('server Codex')).toHaveText('Ready');
      await expect(cell('server OpenCode')).toHaveText('Missing');
      await expect(cell('local Claude')).toHaveText('At limit');
      await expect(table.getByRole('row', { name: /agy/i })).toHaveCount(0);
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
      await expect(detail).toContainText('on PATH');
      await shot(page, info, `missing-${width}`);
      await table.getByRole('columnheader').getByRole('button', { name: /^local / }).click();
      await expect(page.getByRole('region', { name: 'Machine details' })).toContainText('Missing from PATH · agy');
      await shot(page, info, `host-${width}`);
      await code.click();
      await expect(detail).toContainText('laptop · Codex · Ready');
      await expect(detail.locator('.meta')).toContainText('Auto off');
      await expect(detail.getByText(/Test ·/)).toBeVisible();
      await expect(detail).toContainText('Check the install guide');
      await shot(page, info, `ready-${width}`);
      await code.click();
      const refreshed = { ...laptop, agents: { codex, opencode: { ...opencode, free: true } } };
      write('worker-peers.json', { laptop: refreshed, server });
      write('worker-runs.json', [{ ...run, test: false }]);
      const reported = f.show().journal.tasks.find(t => t.id === task)!.reports.at(-1)!.recorded_at;
      await expect(code.locator('time')).toHaveAttribute('datetime', reported, { timeout: 15000 });
      await expect(code.locator('time')).toBeInViewport();
      await expect(code.locator('time')).toHaveText(/\d+\/\d+/);
      await expect(code).not.toHaveAccessibleName(/Test only/);
      await expect(code).toHaveAccessibleName(/Last report [^·]+, Auto off$/);
      await expect(code.locator('.auto')).toHaveCount(0);
      // The controller registered this peer start, so the report is marked as automatic.
      const ledger = new DatabaseSync(join(f.store, 'worker-resume.sqlite'));
      ledger.exec("CREATE TABLE IF NOT EXISTS peer_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, host TEXT NOT NULL, expected TEXT NOT NULL, generation INTEGER NOT NULL, reserved_at INTEGER NOT NULL, agent TEXT, state TEXT NOT NULL CHECK(state IN ('reserved','registered','finished'))) STRICT;");
      ledger.prepare("INSERT INTO peer_starts VALUES(?, ?, 'laptop', '{}', 1, 1, 'codex', 'finished')").run(session, task);
      ledger.close();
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
      // No starter executable or history for agy anywhere. Only this peer's
      // current daemon failure can make its row visible, even with Auto off.
      const failure = { ...missing, missing_cli_at: Date.now() - 1_193_000 };
      write('worker-peers.json', { laptop: { ...refreshed, agents: { ...refreshed.agents, agy: failure } }, server });
      const problem = cell('laptop agy');
      await expect(problem).toHaveText('CLI error');
      await expect(cell('local agy')).toHaveText('Missing');
      const sizes = await table.locator('tbody tr').evaluateAll(rows => rows.map(row => row.getBoundingClientRect().height));
      expect(new Set(sizes).size).toBe(1);
      if (width === 390) {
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
      await expect(problem).toHaveCount(0, { timeout: 15000 });
      await expect(detail).toHaveCount(0);
      write('worker-peers.json', { laptop: { ...refreshed, agents: { ...refreshed.agents, agy: { ...missing, missing_cli_at: Date.now() } } }, server });
      await expect(problem).toHaveAttribute('aria-pressed', 'false');
      await code.click();
      await f.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'Check peer status', expected: 0 });
      await expect(code).toHaveAccessibleName(/Ready, Last report .* · Automatic, Auto unconfirmed$/);
      await expect(detail.locator('.meta')).toContainText('Auto unconfirmed');
      await shot(page, info, `peer-auto-${width}`);
      const expires = Date.now() + 7000;
      write('worker-peers.json', { laptop: { ...refreshed, checked_at: expires - 1_200_000 }, server });
      await expect(code).toHaveAccessibleName(/Ready/);
      // With the exact same file and journal, the open board must age out.
      await expect(code).toHaveAccessibleName(/Stale/, { timeout: 15000 });
      await expect(detail).toContainText('laptop · Codex · Stale');
      await shot(page, info, `stale-${width}`);
      await expect(code.locator('time')).toHaveAttribute('datetime', reported);
      await expect(other).toHaveCount(0);
      await expect(code).not.toHaveAccessibleName(/Ready/);
      write('worker-peers.json', { server });
      await expect(table.getByRole('button', { name: 'laptop No reading' })).toBeVisible();
      await expect(code.locator('time')).toHaveAttribute('datetime', reported);
      await expect(detail).toContainText('No current CLI check');
      await shot(page, info, `no-reading-report-${width}`);
      // Moving the run to this machine drops the peer start it no longer matches.
      const cleared = new DatabaseSync(join(f.store, 'worker-resume.sqlite'));
      cleared.exec('DELETE FROM peer_starts');
      cleared.close();
      write('worker-runs.json', [{ ...run, host: 'local', test: false }]);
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

  test(`Machines separates known peers from missing CLIs at ${width}px`, async ({ browser }, info) => {
    const page = await browser.newPage(screen);
    const f = new Fixture();
    try {
      await f.start();
      const checked_at = Date.now();
      const ready = { profile: 'recognized', observer: true, configured: true, quota: { positive: true, updated_at: checked_at, reset_at: null } };
      const missing = { profile: 'missing', observer: false, configured: false, quota: null };
      const agents = { codex: ready, claude: ready, agy: missing, opencode: missing, muse: missing };
      writeFileSync(join(f.store, 'worker-local.json'), JSON.stringify([{ host: 'dev-workstation', checked_at, agents }, ['desk', 'team-macbookpro']]));
      await page.route('**/vendor/inconsolata-3.5.1/*.woff2', route => route.fulfill({
        path: join('../vendor/overlord/web', new URL(route.request().url()).pathname),
      }));
      await page.route('**/api/state', async route => {
        const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
        await route.fulfill({ response, json: { ...await response.json(), overlord: f.origin } });
      });
      await f.connect(page);
      await page.getByRole('button', { name: 'Machines', exact: true }).click();
      const panel = page.locator('.machines');
      await expect(panel.getByText('Ready', { exact: true })).toHaveCount(2);
      await expect(panel.getByText('No reading', { exact: true })).toHaveCount(2);
      await expect(panel).not.toContainText('Missing');
      await expect.poll(() => page.evaluate(() => Array.from(document.fonts).filter(face => face.family.includes('Inconsolata') && face.status === 'loaded').length)).toBe(2);
      await shot(page, info, `no-reading-${width}`);
      const peer = panel.getByRole('button', { name: 'team-macbookpro No reading' });
      if (width === 390) await peer.tap();
      else await peer.click();
      await expect(panel).toContainText('no CLI survey');
      await shot(page, info, `peer-${width}`);
      const surveys = join(f.store, 'worker-peers.json');
      const reading = JSON.stringify({ 'team-macbookpro': { host: 'team-macbookpro', checked_at, agents } });
      await peer.press('Shift+Tab');
      await page.keyboard.press('Tab');
      await expect(peer).toBeFocused();
      writeFileSync(surveys, reading);
      await expect(panel.getByText('Ready', { exact: true })).toHaveCount(4);
      await expect(panel).not.toContainText('no CLI survey');
      expect(await panel.locator('button').evaluateAll(buttons => buttons.every(el => el.scrollWidth <= el.clientWidth))).toBe(true);
      await shot(page, info, `peer-arrived-${width}`);
      const heading = panel.getByRole('button', { name: /^team-macbookpro Checked/ });
      await expect(heading).toBeFocused({ timeout: 1500 });
      writeFileSync(surveys, '{}');
      await expect(peer).toBeFocused();
      await page.keyboard.press('Shift+Tab');
      const desk = panel.getByRole('button', { name: 'desk No reading' });
      await expect(desk).toBeFocused();
      writeFileSync(surveys, reading);
      await expect(heading).toBeVisible();
      await expect(desk).toBeFocused();
    } finally { await f.closeRouted(page); await page.close(); }
  });

  test(`Machines shows what each host read about itself at ${width}px`, async ({ browser }, info) => {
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
        if (width === 390) await heading.tap();
        else await heading.click();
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
