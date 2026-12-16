import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('a requested terminal command is visible and copyable on a phone', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Help with login', session: 'fixture-codex' })).result.thread as string;
    await f.apply('fixture-codex', { operation: 'comment', thread, body: '사령관이 터미널에서 할 일: old command' });
    const command = 'aws sso login --profile example\nprintf "done"';
    await f.apply('fixture-codex', { operation: 'comment', thread, body: `사령관이 터미널에서 할 일:\n\`\`\`sh\n${command}\n\`\`\`\nThen come back.` });
    await f.apply('commander', { operation: 'comment', thread, body: '사령관이 터미널에서 할 일: this is not an agent request' });
    await page.setViewportSize({ width: 390, height: 664 });
    await f.connect(page);
    await f.zoom(page, 'Everything else', thread);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane.locator('code').filter({ hasText: command })).toBeVisible();
    await page.evaluate(() => { Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: (value: string) => { (window as unknown as { copied: string }).copied = value; return Promise.resolve(); } } }); });
    await pane.getByRole('button', { name: 'Copy', exact: true }).click();
    await expect(pane.getByRole('button', { name: 'Copied' })).toBeVisible();
    expect(await page.evaluate(() => (window as unknown as { copied: string }).copied)).toBe(command);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
    const longCommand = Array.from({ length: 30 }, (_, i) => `echo line-${i}`).join('\n');
    await f.apply('fixture-codex', { operation: 'comment', thread, body: `사령관이 터미널에서 할 일:\n\`\`\`sh\n${longCommand}\n\`\`\`` });
    const preview = pane.locator('code').filter({ hasText: 'echo line-29' });
    await expect(preview).toBeVisible();
    expect((await preview.boundingBox())!.height).toBeLessThan(120);
    await expect(pane.getByRole('button', { name: 'Copy', exact: true })).toBeVisible();
    await page.evaluate(() => { Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: () => Promise.reject(new Error('denied')) } }); });
    await pane.getByRole('button', { name: 'Copy', exact: true }).click();
    await expect(pane.getByRole('alert')).toContainText('Copy failed');
  } finally { await f.close(); }
});

test('opening on a phone warns on a lost response, points to Terminals, and opens the terminal inside the page after a new request', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Login', session: 'fixture-codex' })).result.thread as string;
    await f.apply('fixture-codex', { operation: 'comment', thread, body: '사령관이 터미널에서 할 일: aws sso login' });
    await page.setViewportSize({ width: 390, height: 664 });
    await page.route('**/api/state', async route => {
      const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
      const state = await response.json(); state.overlord = f.origin;
      await route.fulfill({ response, json: state, headers: { ...response.headers(), etag: '' } });
    });
    let calls = 0;
    const keys: string[] = [];
    await page.route('**/api/terminal-open', async route => {
      const request = route.request().postDataJSON() as { key: string; thread: string };
      expect(request.thread).toBe(thread); keys.push(request.key); calls++;
      if (calls === 1) await route.abort();
      else await route.fulfill({ json: { key: request.key, status: 'opened', host: 'local', pane: '%42' } });
    });
    await f.connect(page); await f.zoom(page, 'Everything else', thread);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane.getByText('This machine only')).toHaveCount(0);
    await expect(pane.locator('code').filter({ hasText: 'aws sso login' })).toBeVisible();
    await pane.getByRole('button', { name: 'Open terminal' }).click();
    await expect(pane.getByRole('alert')).toContainText('A window may have opened');
    await pane.getByRole('button', { name: 'Check Terminals', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Terminals', exact: true })).toBeVisible();
    await page.reload();
    await expect(page.getByRole('alert')).toContainText('A window may have opened');
    await page.getByRole('button', { name: 'Open terminal' }).click();
    await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('src', `${f.origin}/embed/t/local/42`);
    await expect(page.getByRole('region', { name: 'Terminal', exact: true }).getByRole('heading')).toContainText('Temporary terminal');
    expect(keys).toHaveLength(2); expect(keys[0]).not.toBe(keys[1]);
    expect(page.url()).toContain(thread);
  } finally { await f.closeRouted(page); }
});
