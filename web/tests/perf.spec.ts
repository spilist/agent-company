import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

// Always-on felt-speed probes against the installed build shape (fixture
// store served by the local build): board open, key input visible, comment
// delivered. Bounds are loose smoke limits; the trend history and its 1.5x
// gate carry the real regression judgment, not this suite.
const trendScript = resolve('scripts/perf-trend.mjs');

function trendCheck(history: unknown): { code: number; stdout: string } {
  const directory = mkdtempSync(join(tmpdir(), 'ac-perf-history-'));
  const file = join(directory, 'perf-history.json');
  writeFileSync(file, JSON.stringify(history));
  try {
    const stdout = execFileSync('node', [trendScript, '--check'], {
      encoding: 'utf8',
      env: { ...process.env, AC_PERF_HISTORY: file },
    });
    return { code: 0, stdout };
  } catch (error) {
    const code = (error as { status?: number }).status ?? 1;
    const stdout = (error as { stdout?: string }).stdout ?? '';
    return { code, stdout };
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
}

test('felt speeds are measured at phone width on the served build', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const stateAt = Date.now();
    const state = await (await fetch(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    const stateBytes = JSON.stringify(state).length;
    expect(stateBytes).toBeGreaterThan(0);

    const t0 = Date.now();
    await f.connect(page);
    const boardOpen = Date.now() - t0;
    expect(boardOpen).toBeGreaterThan(0);
    expect(boardOpen).toBeLessThan(30_000);

    // Composer: zoom, open the post-it input, type until the value shows.
    // A per-probe nonce keeps the comment probe honest: the store copy may
    // already contain the substring "hello" from earlier probes.
    const nonce = `hello-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
    await f.zoom(page, 'Everything else');
    const t1 = Date.now();
    await page.getByRole('button', { name: 'New post-it on Everything else', exact: true }).click();
    const box = page.getByRole('textbox', { name: 'New post-it', exact: true });
    await box.click();
    await box.pressSequentially(nonce, { delay: 0 });
    await page.waitForFunction(expected => {
      const el = document.querySelector('textarea[aria-label="New post-it"]');
      return el && (el as HTMLTextAreaElement).value === expected;
    }, nonce);
    const keyVisible = Date.now() - t1;
    expect(keyVisible).toBeGreaterThan(0);
    expect(keyVisible).toBeLessThan(30_000);

    // Send, then poll the served state until the comment is there.
    await page.getByRole('button', { name: 'Send', exact: true }).click();
    const t2 = Date.now();
    let found = false;
    for (let i = 0; i < 50; i++) {
      const data = await (await fetch(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
      if (JSON.stringify(data).includes(nonce)) { found = true; break; }
      await new Promise(done => setTimeout(done, 100));
    }
    expect(found).toBe(true);
    const commentMs = Date.now() - t2;
    expect(commentMs).toBeLessThan(30_000);
    expect(Date.now() - stateAt).toBeGreaterThan(0);
  } finally {
    await f.close();
  }
});

test('the trend gate exits 1 exactly when a median crosses 1.5 times the previous window', async () => {
  const base = {
    bound: { days: 30, max: 1000 },
    alerts: [],
    updated_at: new Date().toISOString(),
  };
  const sample = (at: string, board: number) => ({
    at, source: 'stand-in', board_open_ms: board, key_ms: 200, comment_ms: 600, verify_s: 300, ci_queue_s: 3, ci_run_s: 400, ci_n: 10, ci_ids: [1],
  });
  const now = Date.now();
  const prevAt = new Date(now - 36 * 3600_000).toISOString();
  const prevAt2 = new Date(now - 37 * 3600_000).toISOString();
  const at = new Date(now).toISOString();

  const calm = trendCheck({
    ...base,
    samples: [sample(prevAt2, 1000), sample(prevAt, 1000), sample(at, 1400)],
  });
  expect(calm.code).toBe(0);
  expect(JSON.parse(calm.stdout).alerts).toEqual([]);

  const crossing = trendCheck({
    ...base,
    samples: [sample(prevAt2, 1000), sample(prevAt, 1000), sample(at, 2000)],
  });
  expect(crossing.code).toBe(1);
  expect(JSON.parse(crossing.stdout).alerts[0].metric).toBe('board_open_ms');
});
