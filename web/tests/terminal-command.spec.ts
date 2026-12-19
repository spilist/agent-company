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

test('a conversation shows a Terminal link only when its receiver has an attached screen', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Login', session: 'fixture-codex' })).result.thread as string;
    await f.apply('fixture-codex', { operation: 'comment', thread, body: '사령관이 터미널에서 할 일: aws sso login' });
    await page.setViewportSize({ width: 390, height: 664 });
    let attached = false;
    const opened: string[] = [];
    await page.route('**/api/terminal-open', async route => { opened.push(route.request().postData() ?? ''); await route.fulfill({ status: 500 }); });
    await page.route('**/api/state', async route => {
      const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
      const state = await response.json(); state.overlord = f.origin;
      state.panes = attached ? { [thread]: { host: 'local', pane: '%42' } } : {};
      await route.fulfill({ response, json: state, headers: { ...response.headers(), etag: '' } });
    });
    await f.connect(page); await f.zoom(page, 'Everything else', thread);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane.locator('code').filter({ hasText: 'aws sso login' })).toBeVisible();
    // Without an attached receiver screen there is no Terminal button, temporary or otherwise.
    await expect(pane.getByRole('button', { name: 'Open terminal' })).toHaveCount(0);
    await expect(pane.getByRole('link', { name: 'Open the terminal' })).toHaveCount(0);
    expect(opened).toEqual([]);
    attached = true;
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    const link = pane.getByRole('link', { name: 'Open the terminal' });
    await expect(link).toBeVisible();
    expect(await link.getAttribute('href')).toContain('/t/local/42');
  } finally { await f.closeRouted(page); }
});
