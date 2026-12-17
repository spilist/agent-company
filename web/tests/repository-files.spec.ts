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
    const row = drawer.getByRole('button', { name: 'hello.md' });
    await expect(row).toBeVisible();
    const results = page.waitForResponse(r => r.url().includes('/api/repo-files?') && new URL(r.url()).searchParams.get('q') === 'hello');
    await drawer.getByRole('searchbox').fill('hello');
    await row.click();
    await results;
    await expect(page.getByRole('article').locator('pre')).toHaveText('<script>window.injected=true</script>\nHello');
    expect(await page.evaluate(() => 'injected' in window)).toBe(false);
    await page.getByRole('button', { name: '← Files' }).click();
    await expect(row).toBeFocused();
    await drawer.getByRole('button', { name: 'Close files' }).click();
    await expect(drawer).toHaveCount(0);
    await page.goForward();
    await page.getByRole('button', { name: '← Back' }).click();
    await expect(page.getByRole('button', { name: 'Files', exact: true })).toBeVisible();
  } finally { await f.close(); }
});

test('repository drawer reads a real file through the workspace server', async ({ page }) => {
  test.skip(process.platform !== 'linux', 'Descriptor-relative repository access is available only on Linux.');
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 664 });
    await f.connect(page);
    await page.getByRole('region', { name: 'ac repository' }).getByRole('link', { name: 'ac', exact: true }).click();
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    const drawer = page.getByRole('dialog', { name: 'Project files' });
    const start = await page.evaluate(() => performance.timeOrigin);
    const readme = drawer.getByRole('button', { name: 'README.md' });
    await readme.click();
    await expect(page.locator('.reader-stage .markdown')).toContainText('live workspace');
    await page.getByRole('button', { name: 'Source' }).click();
    await expect(page.locator('.reader-stage pre')).toContainText('live workspace');
    await page.getByRole('button', { name: 'Preview' }).click();
    await expect(page.locator('.reader-stage .markdown')).toContainText('live workspace');

    const guide = page.getByRole('link', { name: 'AGENTS.md', exact: true });
    const files = page.getByRole('button', { name: '← Files' });
    const forward = page.getByRole('button', { name: 'Forward', exact: true });
    await guide.click();
    await expect(page.locator('.markdown')).toContainText('core operating principles');
    await files.click();
    await expect(readme).toBeFocused();
    await page.goForward();
    await expect(guide).toBeVisible();
    await forward.click();
    await expect(page.locator('.markdown')).toContainText('core operating principles');
    expect(await page.evaluate(() => performance.timeOrigin)).toBe(start);

    // Replace a two-step future with a shorter branch, then start over from Files.
    await page.getByRole('link', { name: 'Development', exact: true }).click();
    await expect(page.locator('.markdown')).toContainText('Install rustup');
    await page.goBack();
    await page.goBack();
    await page.getByRole('link', { name: 'live workspace' }).click();
    await expect(page.locator('.markdown')).toContainText('live SvelteKit workspace');
    await expect(forward).toBeDisabled();
    await files.click();
    await readme.click();
    await expect(guide).toBeVisible();
    await expect(forward).toHaveCount(0);
  } finally { await f.close(); }
});

test('explorer links to overlord for changes in the same tab, and only when overlord is configured', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    if (process.platform !== 'linux') {
      await page.route('**/api/repo-files?*', route => route.fulfill({ json: { dir: '', entries: [{ name: 'README.md', rel: 'README.md', path: 'README.md', is_dir: false, previewable: true }] } }));
      await page.route('**/api/repo-file?*', route => route.fulfill({ json: { text: 'fixture' } }));
    }
    await page.setViewportSize({ width: 390, height: 664 });
    await f.connect(page);
    await page.getByRole('region', { name: 'ac repository' }).getByRole('link', { name: 'ac', exact: true }).click();
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    const drawer = page.getByRole('dialog', { name: 'Project files' });
    await expect(drawer.getByRole('link', { name: '변경사항 보기' })).toHaveCount(0);
    await drawer.getByRole('button', { name: 'Close files' }).click();
    await page.route('**/api/state*', async route => { const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } }); await route.fulfill({ response, json: { ...await response.json(), files: 'https://overlord.test/f/fixture' } }); });
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    await expect(drawer.getByRole('link', { name: '변경사항 보기' })).toBeVisible();
    await expect(drawer.getByRole('link', { name: '변경사항 보기' })).toHaveAttribute('href', 'https://overlord.test/f/fixture');
    await expect(drawer.getByRole('link', { name: '변경사항 보기' })).not.toHaveAttribute('target', /.*/);
    await drawer.getByRole('button', { name: 'README.md' }).click();
    await expect(page.getByRole('link', { name: '변경사항 보기' })).toBeVisible();
  } finally { await f.closeRouted(page); }
});

test('phone search opens a nested image preview', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 664 });
    await page.route('**/api/repo-files?*', async route => {
      const url = new URL(route.request().url());
      const entries = url.searchParams.get('q') === 'logo' ? [{ name: 'logo.png', rel: 'docs/logo.png', path: 'docs/logo.png', is_dir: false, previewable: true }] : [];
      await route.fulfill({ json: { dir: '', entries } });
    });
    await page.route('**/api/repo-file?*', async route => {
      expect(new URL(route.request().url()).searchParams.get('path')).toBe('docs/logo.png');
      const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/aV8AAAAASUVORK5CYII=', 'base64');
      await route.fulfill({ json: { image: [...png], mime: 'image/png' } });
    });
    await f.connect(page);
    await page.getByRole('region', { name: 'ac repository' }).getByRole('link', { name: 'ac', exact: true }).click();
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    const drawer = page.getByRole('dialog', { name: 'Project files' });
    await drawer.getByRole('searchbox', { name: 'Search files' }).fill('logo');
    await drawer.getByRole('button', { name: 'docs/logo.png' }).click();
    const image = drawer.getByRole('img', { name: 'docs/logo.png' });
    await expect(image).toBeVisible();
    await expect.poll(() => image.evaluate((node: HTMLImageElement) => node.naturalWidth)).toBe(1);
  } finally { await f.close(); }
});
