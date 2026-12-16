import { test, expect } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

const path = '/agent-company/?read=file&repo=overlord&path=docs%2FPanes.md';
const source = '# Panes\n\nA **passage** with [relative](Install.md) and `Reading list`.  \n\n## Next\n\n## Details\n\n' + 'More details.\n\n'.repeat(80);

async function documents(f: Fixture) {
  await f.start();
  await f.apply('commander', { operation: 'repository', slug: 'overlord', remote: null, reason: 'Second checkout' });
  const docs = join(f.directory, 'overlord', 'docs');
  await writeFile(join(docs, 'Panes.md'), source);
  await writeFile(join(docs, 'Install.md'), 'Other passage.');
}

test('read and copy while the board is held, then gain links without losing the passage', async ({ page, context }) => {
  const f = new Fixture();
  const board = Promise.withResolvers<void>();
  try {
    await documents(f);
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await f.connect(page);
    const thread = await f.say(page, 'Review the reading list.');
    await f.enroll();
    const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis: f.thread(thread).basis,
      title: 'Reading list', markdown: '[Panes](' + path + ')', critique: { required: 0, reason: 'Routine fixture', exception: null } });
    await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest });
    let reads = 0;
    page.on('request', request => { if (request.url().includes('/api/repo-file?')) reads++; });
    await page.route('**/api/state', async route => { await board.promise; await route.continue(); });
    await page.goto(f.origin + path);
    await expect(page.getByRole('navigation', { name: 'Contents' })).toBeVisible();
    await expect(page.getByRole('link', { name: 'relative' })).toHaveAttribute('href', path.replace('Panes', 'Install'));
    await page.getByRole('button', { name: 'Copy Markdown' }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Copied' })).toBeVisible();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(source);
    const stage = page.locator('.reader-stage');
    const scroll = await stage.evaluate(el => {
      getSelection()!.selectAllChildren(el.querySelector('.markdown p')!);
      el.scrollTop = 200;
      return el.scrollTop;
    });
    expect(scroll).toBeGreaterThan(0);
    board.resolve();
    await expect(page.getByRole('region', { name: 'Linked from' })).toContainText('Reading list');
    expect(await page.evaluate(() => getSelection()?.toString())).toContain('passage');
    expect(await stage.evaluate(el => el.scrollTop)).toBe(scroll);
    await page.evaluate(() => getSelection()!.removeAllRanges());
    await expect(page.locator('.markdown code a')).toHaveText('Reading list');
    expect(reads).toBe(1);
  } finally { board.resolve(); await f.close(); }
});

test('manual copy and pending denial belong only to the open authorized file', async ({ page }) => {
  const f = new Fixture();
  try {
    await documents(f);
    await f.connect(page);
    await page.goto(f.origin + path);
    const copy = page.getByRole('button', { name: 'Copy Markdown' });
    const field = page.getByLabel('Markdown source');
    await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: {
      writeText: () => Promise.reject(new Error('Denied'))
    }, configurable: true }));
    await copy.click();
    await expect(field).toHaveValue(source);
    expect(await field.evaluate((el: HTMLTextAreaElement) => el.value.slice(el.selectionStart, el.selectionEnd))).toBe(source);
    await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: {
      writeText: () => new Promise((_, reject) => window.addEventListener('deny', () => reject(new Error('Denied')), { once: true }))
    } }));
    await copy.click();
    await page.getByRole('link', { name: 'relative' }).click();
    await expect(page.locator('.markdown')).toHaveText('Other passage.');
    await page.evaluate(() => window.dispatchEvent(new Event('deny')));
    await expect(field).toHaveCount(0);
    await copy.click();
    await page.route('**/api/state', route => route.fulfill({ status: 401 }));
    await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
    const login = page.getByLabel('Access key', { exact: true });
    await expect(login).toBeVisible();
    await page.evaluate(() => window.dispatchEvent(new Event('deny')));
    await expect(field.or(copy).or(page.locator('.markdown'))).toHaveCount(0);
    await page.unroute('**/api/state');
    let reads = 0;
    await page.route('**/api/repo-file?*', route => { reads++; return route.fulfill({ status: 403 }); });
    await login.fill(f.token);
    await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
    await expect(login).toBeVisible();
    expect(reads).toBe(0);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.getByRole('alert')).toContainText('403');
    await expect(field.or(copy).or(page.locator('.markdown'))).toHaveCount(0);
  } finally { await f.close(); }
});
