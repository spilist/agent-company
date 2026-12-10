import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('a task reads every scoped source page under one head and reports an incomplete read on a phone', async ({ page }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    const opened = await f.apply('commander', { operation: 'open', title: 'Captured source case', body: 'Show source context', requirements: 'Inspect context.', session: null, consumer: 'fixture-claude' });
    const task = opened.result.object as string;
    let mode: 'ok' | 'empty' | 'changed' | 'denied' | 'pending' | 'restricted' = 'empty';
    await page.route(`**/api/task-sources/${task}?*`, async route => {
      if (mode === 'denied') { await route.fulfill({ status: 403 }); return; }
      const followups = [{ id: 'followup-ready', state: 'ready', recipient: 'fixture-codex', acknowledged: true }, { id: 'followup-unknown', state: 'unknown', recipient: 'fixture-claude', acknowledged: false, reason: 'Origin is unknown.' }, { id: 'followup-pending', state: 'pending', recipient: null, acknowledged: null }];
      if (mode === 'pending') { await route.fulfill({ json: { task, state: 'pending', reason: 'Capture is pending.', followups } }); return; }
      if (mode === 'restricted') { await route.fulfill({ json: { task, state: 'partial', head: 'head', coverage: 'digest', count: 0, earlier_access_incomplete: true, nearest_input_unavailable: true, messages: [], next_offset: null } }); return; }
      const offset = Number(new URL(route.request().url()).searchParams.get('offset'));
      const event = offset ? { id: 'two', timestamp: '2026-12-10T01:00:01Z', content: [{ type: 'text', text: 'Second part of the captured context.' }] } : { id: 'one', timestamp: '2026-12-10T01:00:00Z', content: [{ type: 'text', text: '상황판 아이콘이 토글되는 것처럼' }, { type: 'image' }] };
      await route.fulfill({ json: { task, state: offset ? 'ready' : 'partial', head: mode === 'changed' && offset ? 'changed' : 'head', coverage: 'digest', count: 2, earlier_unknown: !offset, origin_unknown: false, nearest_verified_input: { session: 'provider-session', event: 'two' }, messages: [event], next_offset: offset ? null : 1, followups: mode === 'empty' ? [] : followups } });
    });
    await f.connect(page);
    await page.getByRole('button', { name: 'Boards and decisions' }).click();
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('Show source context');
    await page.getByRole('region', { name: 'Matching conversations' }).getByRole('link').first().click();
    const captured = page.getByRole('region', { name: 'Captured source context' });
    await expect(captured).toContainText('Captured source context · partial');
    await expect(captured).toContainText('Earlier input is not fully known.');
    await expect(captured).toContainText('Some attachments or other non-text content may be unavailable');
    const later = captured.getByRole('region', { name: 'Later terminal input status' });
    await expect(later).toHaveCount(0);
    mode = 'ok';
    await captured.getByRole('button', { name: 'Refresh source status' }).click();
    await expect(later).toContainText('followup-ready · available');
    await expect(later).toContainText('Recipient: fixture-codex · Acknowledged');
    await expect(later).toContainText('followup-unknown · unknown');
    await expect(later).toContainText('Recipient: fixture-claude · Not acknowledged');
    await expect(later).toContainText('followup-pending · pending');
    await expect(later).toContainText('Recipient not recorded · Acknowledgment unknown');
    await expect(captured).toContainText('whether each message relates to this work are unknown');
    await captured.getByText('Read captured messages (2)').click();
    await expect(captured).toContainText('상황판 아이콘이 토글되는 것처럼');
    await expect(captured).toContainText('Second part of the captured context.');
    await expect(captured).toContainText('Nearest verified human input before this tool call; relevance to this work is unknown');
    await expect(captured).toContainText("The mission's cited source may establish delegation authority. Which message is this work's request is unknown.");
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
    await expect(later).toContainText('followup-unknown · unknown');
    mode = 'restricted';
    await captured.getByRole('button', { name: 'Retry source context' }).click();
    await expect(captured).toContainText('Captured source context · partial');
    await expect(captured).toContainText('Earlier inputs are not available to this identity');
    await expect(captured).toContainText('The nearest input is unavailable because its origin could not be verified.');
    await expect(captured).toContainText('Read captured messages (0)');
  } finally { await f.close(); }
});
