import { test, expect } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

test('search finds an earlier message and still finds boards', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'An earlier unique observation remains searchable.');
    await f.reply(page, 'A later response replaces the recent preview.');
    const original = f.show().comments.find(c => c.thread === thread && c.body.includes('unique observation'))!;
    await f.apply('commander', { operation: 'amend', thread, comment: original.id, body: 'Corrected wording.' });
    await page.reload();
    const search = page.getByRole('textbox', { name: 'Find a conversation' });
    await search.fill('unique observation');
    await expect(page.getByRole('region', { name: 'Matching conversations' })).toContainText('unique observation');
    await expect(page.getByRole('region', { name: 'Matching boards' })).toHaveCount(0);
    await search.fill('Everything else');
    await expect(page.getByRole('region', { name: 'Matching boards' }).getByText('Everything else')).toBeVisible();
  } finally { await f.close(); }
});

test('search retrieves an intermediate amendment on demand and shows its complete text', async ({ page, request }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page, 'Original wording.');
    const original = f.show().comments.find(c => c.thread === thread)!;
    const historical = 'A distinctive MIDDLE revision has Korean 내용 and a full ending beyond the preview. ' + 'More text. '.repeat(20) + 'Final detail.';
    await f.apply('commander', { operation: 'amend', thread, comment: original.id, body: historical });
    await f.apply('commander', { operation: 'amend', thread, comment: original.id, body: 'Latest wording.' });
    const endpoint = `${f.origin}/agent-company/api`;
    expect((await request.get(`${endpoint}/amendment-search?q=middle`)).status()).toBe(401);
    const headers = { Authorization: `Bearer ${f.token}` };
    const state = await (await request.get(`${endpoint}/state`, { headers })).text();
    expect(state).not.toContain(historical);
    const result = await (await request.get(`${endpoint}/amendment-search?q=middle`, { headers })).json();
    expect(result.matches[0]).toMatchObject({ thread, message: original.id, body: historical });
    await page.reload();
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('middle');
    const earlier = page.getByRole('region', { name: 'Matching earlier revisions' });
    await expect(earlier).toContainText('MIDDLE revision');
    await earlier.getByText('Read earlier revision').click();
    await expect(earlier.getByText(historical, { exact: true })).toBeVisible();
  } finally { await f.close(); }
});
