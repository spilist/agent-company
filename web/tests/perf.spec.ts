import { test, expect } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

const shots = resolve('../target/web-test-results');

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

    // Key input visible: one keystroke into the composer.
    const form = await f.fresh(page);
    const input = form.getByRole('textbox', { name: 'New post-it', exact: true });
    const keyStart = Date.now();
    await input.fill('');
    await page.keyboard.press('x');
    await expect(input).toHaveValue('x');
    const key_ms = Date.now() - keyStart;
    expect(key_ms).toBeGreaterThan(0);

    // Comment delivered: nonce must appear in state, not a pre-existing word.
    const nonce = `perf-nonce-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
    const shown = f.show();
    const thread = shown.threads[0]?.id;
    expect(thread).toBeTruthy();
    const commentStart = Date.now();
    await f.apply('commander', { operation: 'comment', thread, body: nonce });
    await expect.poll(() => JSON.stringify(f.show()), { timeout: 5000 }).toContain(nonce);
    const comment_ms = Date.now() - commentStart;

    // Record for the collector: CI uploads this artifact, the host imports it.
    const out = { source: 'perf.spec always-on', board_open_ms, key_ms, comment_ms };
    if (process.env.AC_PERF_SERIES) {
      mkdirSync(resolve('../target'), { recursive: true });
      writeFileSync(resolve('../target/perf-spec.json'), JSON.stringify(out, null, 2));
    }
    mkdirSync(shots, { recursive: true });
    await page.screenshot({ path: join(shots, 'perf-board.png') });
    expect(out.comment_ms).toBeGreaterThan(0);
  } finally {
    await f.close();
  }
});
