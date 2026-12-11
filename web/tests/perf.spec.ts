import { test, expect } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

test('felt speeds are timed hands-free and recorded for the trend', async ({ page }) => {
  const f = new Fixture();
  await f.start();
  try {
    await f.connect(page);
    await f.say(page);
    // Board open: root load to whiteboard visible.
    const boardStart = Date.now();
    await page.goto(`${f.origin}/agent-company/`);
    await page.getByRole('region', { name: 'Everything else whiteboard', exact: true }).waitFor({ state: 'visible' });
    const board_open_ms = Date.now() - boardStart;
    expect(board_open_ms).toBeGreaterThan(0);

    // Key input visible: one keystroke into the composer, timed from before clear to value shown.
    const form = await f.fresh(page);
    const input = form.getByRole('textbox', { name: 'New post-it', exact: true });
    const keyStart = Date.now();
    await input.fill('');
    await page.keyboard.press('x');
    await expect(input).toHaveValue('x');
    const key_ms = Date.now() - keyStart;
    expect(key_ms).toBeGreaterThan(0);

    // Comment state-visible: nonce must appear in state, not a pre-existing word.
    // Measures state visibility, not worker inbox delivery.
    const nonce = `perf-nonce-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    const shown = f.show();
    const thread = shown.threads[0]?.id;
    expect(thread).toBeTruthy();
    const commentStart = Date.now();
    await f.apply('commander', { operation: 'comment', thread, body: nonce });
    await expect.poll(() => JSON.stringify(f.show()), { timeout: 5000 }).toContain(nonce);
    const comment_ms = Date.now() - commentStart;

    // Record for the collector: CI uploads this artifact, the host imports it
    // via the host timer's collect step (absolute series path already named).
    const out = { at: new Date().toISOString(), source: 'perf.spec always-on', board_open_ms, key_ms, comment_ms };
    mkdirSync(resolve('../target'), { recursive: true });
    writeFileSync(resolve('../target/perf-spec.json'), JSON.stringify(out, null, 2));
    // No screenshot: the numbers above are the assertion, a PNG would be dead data.
    expect(out.comment_ms).toBeGreaterThan(0);
  } finally {
    await f.close();
  }
});

test('perf-trend gate exits 1 on a crossing series and 0 on a calm one', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'perf-gate-'));
  mkdirSync(join(dir, 'evidence'), { recursive: true });
  const series = join(dir, 'evidence', 'perf-series.jsonl');
  const collector = resolve('../scripts/perf-trend.mjs');
  const base = { source: 'gate-test', board_open_ms: 1000, key_ms: 100, comment_ms: 100, verify_s: 100, ci_queue_s: 20, ci_run_s: 400, ci_n: 10, ci_ids: [1] };
  const row = (hoursAgo: number, board: number) => ({ ...base, at: new Date(Date.now() - hoursAgo * 3600 * 1000).toISOString(), board_open_ms: board });
  const runCheck = () => {
    try {
      const out = execFileSync('node', [collector, '--check', '--series', series], { encoding: 'utf8' });
      return { code: 0, out };
    } catch (error: unknown) {
      const e = error as { status?: number; stdout?: string };
      return { code: e.status ?? 1, out: String(e.stdout ?? '') };
    }
  };
  // Crossing: prev median 1000, recent 2000 -> exit 1.
  writeFileSync(series, [row(30, 1000), row(28, 1000), row(2, 2000)].map(r => JSON.stringify(r)).join('\n') + '\n');
  expect(runCheck().code).toBe(1);
  // Calm: recent 1100 stays under 1.5x -> exit 0.
  writeFileSync(series, [row(30, 1000), row(28, 1000), row(2, 1100)].map(r => JSON.stringify(r)).join('\n') + '\n');
  expect(runCheck().code).toBe(0);
});
