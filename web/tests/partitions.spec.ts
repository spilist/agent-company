import { test, expect } from '@playwright/test';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { started, open, pane } from './comment-fixture.ts';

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
    await expect(pane(page)).toContainText('Coverage of this message is unknown.');
  } finally { await f.close(); }
});

test('phone creates and revises a partition without losing the original text', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const f = await started(page, ['첫째 둘째']);
  try {
    const message = f.show().comments.find(c => c.body === '첫째 둘째')!;
    await f.apply('fixture-codex', { operation: 'comment', thread: message.thread, body: '첫째에 대한 답' });
    const key = (await readFile(join(f.store, 'credentials/fixture-codex.key'), 'utf8')).trim();
    await page.evaluate(key => sessionStorage.setItem('ac.workspace.access', key), key);
    await page.reload();
    await open(page, '첫째 둘째');
    await pane(page).getByRole('button', { name: 'Interpret message' }).click();
    const form = pane(page).getByRole('form', { name: 'Interpret message' });
    const text = form.getByLabel('Message text');
    await text.evaluate((el: HTMLTextAreaElement) => { el.focus(); el.setSelectionRange(3, 3); el.dispatchEvent(new Event('select', { bubbles: true })); });
    await form.getByRole('button', { name: 'Split at cursor' }).click();
    await form.getByLabel('Outcome').first().selectOption('answered');
    await form.getByLabel('Destination').selectOption({ label: '첫째에 대한 답' });
    await form.getByRole('button', { name: 'Save interpretation' }).click();
    await expect(pane(page)).toContainText('첫째 ” · answered');
    await expect(pane(page)).toContainText('“둘째” · unknown');
    await pane(page).getByRole('button', { name: 'Edit interpretation' }).click();
    await form.getByRole('button', { name: 'Merge with next' }).click();
    await form.getByRole('button', { name: 'Save interpretation' }).click();
    await expect(pane(page)).toContainText('“첫째 둘째” · unknown');
    const records = f.show().message_partitions!.filter(p => p.source === message.id);
    expect(records).toHaveLength(2);
    expect(records[0].current).toBe(false);
    expect(records[1].current).toBe(true);
  } finally { await f.close(); }
});
