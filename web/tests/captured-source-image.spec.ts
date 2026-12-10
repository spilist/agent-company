import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('captured image is inspectable on a phone, and unsupported content stays unknown', async ({ page }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start();
    const opened = await f.apply('commander', { operation: 'open', title: 'Captured image', body: 'Inspect image', requirements: 'Read the image.', session: null, consumer: 'fixture-claude' });
    const task = opened.result.object as string;
    await page.route(`**/api/task-sources/${task}?*`, async route => {
      await route.fulfill({ json: { task, state: 'partial', head: 'head', coverage: 'coverage', count: 1, messages: [{ id: 'one', timestamp: '2026-12-10T01:00:00Z', content: [
        { type: 'text', text: 'Image from the input' },
        { type: 'image', source: { type: 'base64', media_type: 'image/png', data: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+/a3sAAAAASUVORK5CYII=' } },
        { type: 'image', source: { type: 'url', url: 'https://example.invalid/image.png' } },
      ] }], next_offset: null } });
    });
    await f.connect(page);
    await page.getByRole('button', { name: 'Boards and decisions' }).click();
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('Inspect image');
    await page.getByRole('region', { name: 'Matching conversations' }).getByRole('link').first().click();
    const captured = page.getByRole('region', { name: 'Captured source context' });
    await expect(captured).toContainText('Captured source context · partial');
    await captured.getByText('Read captured messages (1)').click();
    await expect(captured.getByRole('img', { name: 'Attached to captured input' })).toBeVisible();
    await expect(captured).toContainText('Attached image cannot be inspected here.');
  } finally { await f.close(); }
});
