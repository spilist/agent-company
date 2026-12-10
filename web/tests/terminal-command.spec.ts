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
