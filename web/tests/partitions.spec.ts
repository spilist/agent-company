import { test, expect } from '@playwright/test';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { started, open, pane } from './comment-fixture.ts';
import { persistAndClose, whole } from '../playwright.config.ts';

test('phone shows a message partition and returns to unknown after an edit', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const f = await started(page, ['첫째 둘째']);
  try {
    const message = f.show().comments.find(c => c.body === '첫째 둘째')!;
    await f.apply('fixture-codex', { operation: 'partition', thread: message.thread, source: message.id, digest: message.source.snapshot, previous: null, spans: [{ start: 0, end: new TextEncoder().encode(message.body).length, kind: 'unknown', reference: null, reason: null }] });
    await page.reload();
    await open(page, '첫째 둘째');
    await expect(pane(page)).toContainText('Proposed interpretation');
    await expect(pane(page)).toContainText('첫째 둘째” · unknown');
    await f.apply('commander', { operation: 'amend', thread: message.thread, comment: message.id, body: '수정된 글' });
    await page.reload();
    const edited = pane(page).locator('article.message').filter({ hasText: '수정된 글' });
    await expect(edited).toBeVisible();
    await expect(edited).not.toContainText('Proposed interpretation');
    const missing = edited.getByText('No record shows how each part of this message was handled.');
    await expect(missing).toBeHidden();
    await edited.getByLabel('Message options').click();
    await expect(missing).toBeVisible();
  } finally { await f.close(); }
});

test('capture records a missing whiteboard as a product observation', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-observation-'));
  const marker = join(dir, 'observation');
  const locator = {
    or: () => locator,
    first: () => locator,
    waitFor: async () => { throw new Error('whiteboard missing'); },
  };
  const page = { getByRole: () => locator };
  try {
    await expect(whole(page as never, marker)).rejects.toThrow('whiteboard missing');
    expect(await readFile(marker, 'utf8')).toContain('whiteboard missing');
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('capture keeps completed measurements when browser shutdown fails', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'capture-measurements-'));
  const output = join(dir, 'measurements.json');
  const report = [{ screen: 'level0', size: '1280x800', file: 'level0-1280x800.png' }];
  try {
    await persistAndClose(output, report, { close: async () => { throw new Error('shutdown failed'); } });
    expect(JSON.parse(await readFile(output, 'utf8'))).toEqual(report);
  } finally { await rm(dir, { recursive: true, force: true }); }
});
