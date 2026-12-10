import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('task shows outstanding correction recipient and version on a phone', async ({ page }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    const opened = await f.apply('commander', { operation: 'open', title: 'Correction visibility', body: 'Review work', requirements: 'Inspect the correction.', session: null, consumer: 'fixture-claude' });
    const task = opened.result.object as string;
    let outstanding = true;
    await page.route('**/agent-company/api/state', async route => {
      const headers = { ...route.request().headers() };
      delete headers['if-none-match'];
      const response = await route.fetch({ headers });
      const state = await response.json();
      state.work_sources = [...(state.work_sources ?? []).filter((s: { task?: string }) => s.task !== task), {
        task, thread: 'originating-conversation', state: 'verified',
        pending_corrections: outstanding ? [{ comment: 'source-message-1', session: 'fixture-codex', version: 17 }] : [],
      }];
      await route.fulfill({ response, json: state });
    });
    await f.connect(page);
    await page.getByRole('button', { name: 'Boards and decisions' }).click();
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('Review work');
    await page.getByRole('region', { name: 'Matching conversations' }).getByRole('link').first().click();
    const pending = page.getByRole('region', { name: 'Pending corrections' });
    await expect(pending).toContainText('Awaiting receipt by fixture-codex');
    await expect(pending).toContainText('source-message-1');
    await expect(pending).toContainText('version 17');
    outstanding = false;
    await expect(pending).toHaveCount(0);
  } finally { await f.close(); }
});
