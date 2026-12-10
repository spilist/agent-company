import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('a task reads every scoped source page under one head and reports an incomplete read on a phone', async ({ page }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    const opened = await f.apply('commander', { operation: 'open', title: 'Captured source case', body: 'Show source context', requirements: 'Inspect context.', session: null, consumer: 'fixture-claude' });
    const task = opened.result.object as string;
    let mode: 'ok' | 'changed' | 'denied' | 'pending' = 'ok';
    await page.route(`**/api/task-sources/${task}?*`, async route => {
      if (mode === 'denied') { await route.fulfill({ status: 403 }); return; }
      if (mode === 'pending') { await route.fulfill({ json: { task, state: 'pending', reason: 'Capture is pending.' } }); return; }
      const offset = Number(new URL(route.request().url()).searchParams.get('offset'));
      const event = offset ? { id: 'two', timestamp: '2026-12-10T01:00:01Z', content: [{ type: 'text', text: 'Second part of the captured context.' }] } : { id: 'one', timestamp: '2026-12-10T01:00:00Z', content: [{ type: 'text', text: '상황판 아이콘이 토글되는 것처럼' }] };
      await route.fulfill({ json: { task, state: offset ? 'ready' : 'partial', head: mode === 'changed' && offset ? 'changed' : 'head', coverage: 'digest', count: 2, earlier_unknown: !offset, origin_unknown: false, messages: [event], next_offset: offset ? null : 1 } });
    });
    await f.connect(page);
    await page.getByRole('button', { name: 'Boards and decisions' }).click();
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('Show source context');
    await page.getByRole('region', { name: 'Matching conversations' }).getByRole('link').first().click();
    const captured = page.getByRole('region', { name: 'Captured source context' });
    await expect(captured).toContainText('Captured source context · partial');
    await expect(captured).toContainText('Earlier input is not fully known.');
    await expect(captured).toContainText('whether each message relates to this work are unknown');
    await captured.getByText('Read captured messages (2)').click();
    await expect(captured).toContainText('상황판 아이콘이 토글되는 것처럼');
    await expect(captured).toContainText('Second part of the captured context.');
    mode = 'changed';
    await page.reload();
    await expect(captured).toContainText('Captured source context · unknown');
    await expect(captured).toContainText('Source context changed while loading.');
    await expect(captured).not.toContainText('Second part of the captured context.');
    mode = 'denied';
    await captured.getByRole('button', { name: 'Retry source context' }).click();
    await expect(captured).toContainText('Source context could not be loaded for this identity.');
    mode = 'pending';
    await captured.getByRole('button', { name: 'Retry source context' }).click();
    await expect(captured).toContainText('Captured source context · pending');
    await expect(captured).toContainText('Capture is pending.');
  } finally { await f.close(); }
});
