import { test, expect } from '@playwright/test';
import { started, open, pane } from './comment-fixture.ts';

test('phone shows a message partition and returns to unknown after an edit', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const f = await started(page, ['첫째 둘째']);
  try {
    const message = (await f.state()).comments.find(c => c.body === '첫째 둘째')!;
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
