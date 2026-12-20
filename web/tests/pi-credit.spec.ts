import { test, expect, type Page, type Route } from '@playwright/test';
import { resolve } from 'node:path';
import type { Listing } from '../src/workspace.ts';

function state(at = Date.now(), mutate?: (data: any) => void) {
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

function credit(at: number, overrides: Record<string, unknown> = {}) {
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

async function connect(page: Page, quotas: (route: Route) => Promise<void>, checked = Date.now(), mutate?: (data: any) => void) {
  const { data } = state(checked, mutate);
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

for (const [width, height] of [[390, 664], [390, 844], [1280, 844]] as const) {
  test(`Pi credits show exact per-machine balance, status, expiry and spending at ${width}x${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.clock.install();
    const started = Date.now();
    await connect(page, route => route.fulfill({ json: {
      updated_at: started,
      accounts: [{ id: 'codex-one', provider: 'codex', number: 1, updated_at: started, current: true, windows: [{ label: '7d', remaining: 86, resets_at: Math.floor(started / 1000) + 3600 }] }],
      credits: [
        { host: 'local', cli: 'pi', checked_at: started, ...credit(started) },
        { host: 'laptop', cli: 'pi', checked_at: started, ...credit(started, { balance_micros: 7_000_000, available_balance_micros: 7_000_000, credit_limit_micros: null, model_credits: [], spending_limit: null }) },
        { host: 'server', cli: 'pi', checked_at: started, observed_at: started - 1000, error: null, fresh: true,
          snapshot: { ...credit(started).snapshot, balance_micros: 0, available_balance_micros: 0, key_status: 'suspended', suspension_reason: 'insufficient_balance', model_credits: [], spending_limit: null } },
      ],
    } }), started);
    await page.getByRole('button', { name: 'Tokens', exact: true }).click();
    const panel = page.locator('.rail-panel');
    const table = page.getByRole('table', { name: 'Machines and CLIs' });
    const row = table.locator('tbody tr').filter({ has: page.getByRole('img', { name: 'Pi', exact: true }) });
    await expect(row).toContainText('$12.340000 · Active · 1 model credit');
    await expect(row).toContainText('local');
    await expect(row).toContainText('1 need check');
    await expect(row).toContainText('+2 machines');
    await expect(table.getByRole('button', { name: /^local Pi/ })).toContainText('$12.340000');
    await expect(table.getByRole('button', { name: /^laptop Pi/ })).toContainText('$7.000000');
    await expect(table.getByRole('button', { name: /^server Pi/ })).toContainText('Suspended');
    await expect(table.getByRole('button', { name: /^server Pi/ })).not.toContainText('Ready');
    await expect(page.locator('.quota').filter({ has: page.getByRole('img', { name: 'Codex 1' }) })).toContainText('86%');
    expect(await page.locator('.rail-panel').textContent()).not.toContain('$19.340000');
    expect(await page.locator('.rail-panel').textContent()).not.toContain('$24.680000');

    await table.getByRole('button', { name: /^local Pi/ }).click();
    const detail = page.getByRole('region', { name: 'CLI details' });
    await expect(detail).toBeInViewport();
    await expect(detail).toContainText('OpenGateway credits');
    await expect(detail).toContainText('Balance $12.340000 USD');
    await expect(detail).toContainText('Credit line $0.000000 USD');
    await expect(detail).toContainText('Available $12.340000 USD');
    await expect(detail).toContainText('Key active');
    await expect(detail).toContainText(/Applicable model credits: \$5\.000000 USD expires \d{4}-\d{2}-\d{2}T/);
    await expect(detail).toContainText(/Key spending limit · hard · spend as of \d{4}-\d{2}-\d{2}T/);
    await expect(detail).toContainText(/Daily: \$0\.250000 spent of \$1\.500000 · \$1\.250000 remaining · resets \d{4}-\d{2}-\d{2}T/);
    await expect(detail).toContainText(/Monthly: \$10\.200000 spent of \$50\.000000 · \$39\.800000 remaining · resets \d{4}-\d{2}-\d{2}T/);
    await expect(detail).toContainText(/observed \d{4}-\d{2}-\d{2}T/);
    await expect(detail).not.toContainText('bills it, so ac cannot read its usage');

    await table.getByRole('button', { name: /^laptop Pi/ }).click();
    await expect(detail).toContainText('Balance $7.000000 USD');
    await expect(detail).toContainText('Credit line none');
    await expect(detail).toContainText('Applicable model credits: none');

    await table.getByRole('button', { name: /^server Pi/ }).click();
    await expect(detail).toContainText('Key suspended · insufficient_balance');
    await expect(detail).toContainText('Key spending limit: none');
    await expect(detail).toContainText('Applicable model credits: none');

    const overflow = await panel.evaluate(el => [...el.querySelectorAll('.credit, .brief, .sample, .quota')].filter(child => child.scrollWidth > child.clientWidth).map(child => child.textContent));
    expect(overflow).toEqual([]);
    await page.getByRole('button', { name: 'Machines', exact: true }).click();
    await expect(panel).toBeVisible();
    await expect(table.getByRole('button', { name: /^laptop Pi/ })).toContainText('$7.000000');
  });
}

test('a Pi credit failure clears to a fresh balance and expired model credit is not usable', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.clock.install();
  const started = Date.now();
  let phase = 0;
  await connect(page, route => {
    const at = started + 20_000;
    const credits = phase === 0
      ? [{ host: 'local', cli: 'pi', checked_at: started, fresh: true, observed_at: started, error: 'invalid', snapshot: null }]
      : [{ host: 'local', cli: 'pi', checked_at: started, fresh: true, observed_at: at, error: null, snapshot: {
          ...credit(at).snapshot, balance_micros: 0, available_balance_micros: 0, credit_limit_micros: 0,
          model_credits: [{ remaining_micros: 5_000_000, expires_at: started + 25_000 }], spending_limit: null,
        } }];
    return route.fulfill({ json: { updated_at: started, accounts: [], credits } });
  }, started);
  await page.getByRole('button', { name: 'Tokens', exact: true }).click();
  const table = page.getByRole('table', { name: 'Machines and CLIs' });
  const cell = table.getByRole('button', { name: /^local Pi/ });
  await expect(cell).toContainText('Credits failed');
  await expect(cell).toContainText('Invalid response');
  phase = 1;
  await page.clock.fastForward(16_000);
  await expect(cell).toContainText('$0.000000');
  await expect(cell).not.toContainText('Credits failed');
  await cell.click();
  const detail = page.getByRole('region', { name: 'CLI details' });
  await expect(detail).toContainText('Balance $0.000000 USD');
  await expect(detail).toContainText('Applicable model credits: $5.000000 USD expires');
  await expect(detail).not.toContainText('(expired)');
  await page.clock.fastForward(20_000);
  await expect(detail).toContainText('(expired)');
  await expect(cell).toContainText('No credit');
  await page.clock.fastForward(1_210_000);
  await expect(cell).toContainText('Credits stale');
  await expect(cell).toContainText('Stale');
});

test('an old peer survey without credits shows No reading and preserves allowlist status', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const started = Date.now();
  await connect(page, route => route.fulfill({ json: { updated_at: started, accounts: [] } }), started);
  await page.getByRole('button', { name: 'Tokens', exact: true }).click();
  const table = page.getByRole('table', { name: 'Machines and CLIs' });
  const row = table.locator('tbody tr').filter({ has: page.getByRole('img', { name: 'Pi', exact: true }) });
  await expect(row).toContainText('OpenGateway · No reading');
  await expect(table.getByRole('button', { name: /^local Pi/ })).toContainText('Unconfirmed');
});

test('a fresh suspended credit does not hide Profile not allowed', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const started = Date.now();
  await connect(page, route => route.fulfill({ json: {
    updated_at: started, accounts: [],
    credits: [{ host: 'local', cli: 'pi', checked_at: started, observed_at: started, fresh: true, error: null,
      snapshot: { ...credit(started).snapshot, balance_micros: 0, available_balance_micros: 0, key_status: 'suspended', suspension_reason: 'insufficient_balance', model_credits: [], spending_limit: null } }],
  } }), started, data => {
    data.seat.machines[0].agents[0].availability = 'Profile not allowed';
    data.seat.machines[0].agents[0].route = { profile: 'pi', provider: 'opengateway', readable: false, listed: false };
  });
  await page.getByRole('button', { name: 'Tokens', exact: true }).click();
  const table = page.getByRole('table', { name: 'Machines and CLIs' });
  const cell = table.getByRole('button', { name: /^local Pi/ });
  await expect(cell).toContainText('Not allowed');
  await expect(cell).toContainText('Suspended');
  await expect(cell).toHaveAttribute('aria-label', 'local Pi, Not allowed, Auto off');
  await cell.click();
  const detail = page.getByRole('region', { name: 'CLI details' });
  await expect(detail).toContainText('local · Pi · Not allowed');
  await expect(detail).toContainText('OpenGateway credits');
});
