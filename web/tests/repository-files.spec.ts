import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('commander browses and safely previews repository text on a phone', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 664 });
    await page.route('**/api/repo-files?*', async route => {
      const request = route.request(), url = new URL(request.url());
      expect(request.headers().authorization).toBe(`Bearer ${f.token}`);
      expect(url.searchParams.get('repo')).toBe('ac');
      const dir = url.searchParams.get('dir') ?? '';
      await route.fulfill({ json: { dir, entries: dir ? [{ name: 'hello.md', rel: 'docs/hello.md', path: 'docs/hello.md', is_dir: false, previewable: true }] : [{ name: 'docs', rel: 'docs', path: 'docs', is_dir: true, previewable: false }] } });
    });
    await page.route('**/api/repo-file?*', async route => {
      expect(new URL(route.request().url()).searchParams.get('path')).toBe('docs/hello.md');
      await route.fulfill({ json: { text: '<script>window.injected=true</script>\nHello' } });
    });
    await f.connect(page);
    await page.getByRole('region', { name: 'ac repository' }).getByRole('link', { name: 'ac', exact: true }).click();
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    const drawer = page.getByRole('dialog', { name: 'Project files' });
    await drawer.getByRole('button', { name: 'docs/' }).click();
    await drawer.getByRole('button', { name: 'hello.md' }).click();
    await expect(drawer.locator('pre')).toHaveText('<script>window.injected=true</script>\nHello');
    expect(await page.evaluate(() => 'injected' in window)).toBe(false);
    await drawer.getByRole('button', { name: '← Back' }).click();
    await expect(drawer.getByRole('button', { name: 'hello.md' })).toBeVisible();
    await drawer.getByRole('button', { name: 'Close files' }).click();
    await expect(drawer).toHaveCount(0);
  } finally { await f.close(); }
});

test('repository drawer reads a real file through the workspace server', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 664 });
    await f.connect(page);
    await page.getByRole('region', { name: 'ac repository' }).getByRole('link', { name: 'ac', exact: true }).click();
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    const drawer = page.getByRole('dialog', { name: 'Project files' });
    await drawer.getByRole('button', { name: 'README.md' }).click();
    await expect(drawer.locator('pre')).toContainText('live workspace');
  } finally { await f.close(); }
});
