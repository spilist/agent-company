import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

const widths = [['phone', 390, 844], ['desktop', 1280, 800]] as const;
const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
const open = (page: Page, title: string) => page.getByRole('button', { name: `Open conversation: ${title}`, exact: true }).click();
const kept = (page: Page) => page.getByRole('group', { name: 'Written message', exact: true });

async function started(page: Page, width: number, height: number) {
  const f = new Fixture();
  await f.start();
  await page.setViewportSize({ width, height });
  for (const body of ['Alpha plan', 'Beta plan']) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' });
  await f.connect(page);
  return f;
}

for (const [name, width, height] of widths) {
  test(`the input sits at the bottom of its conversation and a board has only its new post-it input at ${name} width`, async ({ page }, info) => {
    const f = await started(page, width, height);
    try {
      await expect(page.locator('.composer-dock')).toHaveCount(0);
      await expect(page.getByRole('textbox')).toHaveCount(1);
      await expect(page.getByRole('textbox', { name: 'Find a conversation', exact: true })).toBeVisible();
      const board = page.getByRole('region', { name: 'Main whiteboard', exact: true });
      const fresh = await f.fresh(page);
      expect(await board.evaluate((b, form) => b.contains(form), await fresh.elementHandle())).toBe(true);
      await expect(fresh.getByRole('textbox', { name: 'New post-it', exact: true })).toBeFocused();
      await page.screenshot({ path: info.outputPath(`board-${name}.png`) });
      await page.getByRole('button', { name: 'New post-it on Main', exact: true }).click();
      await expect(fresh).toBeHidden();

      await open(page, 'Alpha plan');
      const form = pane(page).getByRole('form', { name: 'Message composer', exact: true });
      await expect(form.getByRole('textbox', { name: 'Message', exact: true })).toBeVisible();
      await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toHaveCount(1);
      await expect.poll(async () => {
        const p = (await pane(page).boundingBox())!; const c = (await form.boundingBox())!; const b = (await pane(page).locator('.pane-body').boundingBox())!;
        return Math.abs(p.y + p.height - (c.y + c.height)) <= 1 && b.y + b.height <= c.y + 1 && p.y + p.height <= height && c.width <= p.width;
      }).toBe(true);
      for (const view of ['Knowledge', 'Work & evidence', 'Conversation']) { await pane(page).getByRole('button', { name: view, exact: true }).click(); await expect(form).toBeVisible(); }
      await page.screenshot({ path: info.outputPath(`conversation-${name}.png`) });
    } finally { await f.close(); }
  });

  test(`messages written on several post-its stay written, can be changed, survive reload and leave together by one send or shortcut at ${name} width`, async ({ page }, info) => {
    const f = await started(page, width, height);
    try {
      const posted = f.show().comments.length;
      await open(page, 'Alpha plan');
      const message = pane(page).getByRole('textbox', { name: 'Message', exact: true });
      await message.fill('Alpha note');
      await message.press('Control+Enter');
      await expect(kept(page)).toContainText('Written; not sent');
      await expect(kept(page)).toContainText('Alpha note');
      await expect(message).toHaveValue('');
      await message.fill('Alpha extra');
      await message.press('Meta+Enter');
      await expect(kept(page)).toHaveCount(2);
      await kept(page).nth(1).getByRole('button', { name: 'Delete', exact: true }).click();
      await expect(kept(page)).toHaveCount(1);
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();

      await open(page, 'Beta plan');
      await message.fill('Beta nite');
      await pane(page).getByRole('button', { name: 'Write', exact: true }).click();
      await kept(page).getByRole('button', { name: 'Edit', exact: true }).click();
      await pane(page).getByRole('textbox', { name: 'Edit written message', exact: true }).fill('Beta note');
      await kept(page).getByRole('button', { name: 'Save', exact: true }).click();
      await expect(kept(page)).toContainText('Beta note');
      await page.screenshot({ path: info.outputPath(`written-${name}.png`) });
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();

      const fresh = await f.fresh(page);
      await fresh.getByRole('textbox', { name: 'New post-it', exact: true }).fill('Gamma plan');
      await fresh.getByRole('button', { name: 'Write', exact: true }).click();
      await expect(fresh.getByRole('group', { name: 'Written message', exact: true })).toContainText('Gamma plan');
      expect(f.show().comments.length, 'nothing has left the page').toBe(posted);

      await page.reload();
      const send = page.getByRole('button', { name: 'Send 3 written', exact: true });
      await expect(send).toBeVisible();
      await expect(page.locator('[data-thread] .kept')).toHaveText(['1 written; not sent', '1 written; not sent']);
      await expect(page.getByRole('form', { name: 'New post-it composer', exact: true })).toContainText('Gamma plan');
      await page.screenshot({ path: info.outputPath(`before-send-${name}.png`), fullPage: true });
      await page.locator('body').press('Control+Shift+Enter');
      await expect(send).toBeHidden();
      await expect(kept(page)).toHaveCount(0);
      await expect.poll(() => f.show().comments.slice(posted).map(c => c.body)).toEqual(['Alpha note', 'Beta note', 'Gamma plan']);
      const alpha = f.show().comments.find(c => c.body === 'Alpha plan')!.thread;
      expect(f.show().comments.find(c => c.body === 'Alpha note')!.thread).toBe(alpha);
      await expect(page.getByRole('button', { name: 'Open conversation: Gamma plan', exact: true })).toBeVisible();

      await open(page, 'Alpha plan');
      await message.fill('Alpha last');
      await message.press('Control+Shift+Enter');
      await expect.poll(() => f.show().comments.at(-1)!.body).toBe('Alpha last');
      await expect(kept(page)).toHaveCount(0);
      await message.fill('Alpha held');
      await message.press('Control+Enter');
      await page.getByRole('button', { name: 'Send 1 written', exact: true }).click();
      await expect.poll(() => f.show().comments.at(-1)!.body).toBe('Alpha held');
    } finally { await f.close(); }
  });

  test(`a sent message is corrected in place by its author alone and its receiver is owed the correction at ${name} width`, async ({ page }, info) => {
    const f = await started(page, width, height);
    try {
      const original = f.show().comments.find(c => c.body === 'Alpha plan')!;
      await f.apply('fixture-codex', { operation: 'comment', thread: original.thread, body: 'An agent reply' });
      await f.apply('fixture-codex', { operation: 'acknowledge', thread: original.thread, comment: original.id });
      await open(page, 'Alpha plan');
      const own = pane(page).getByRole('article', { name: 'Message from You', exact: true });
      await expect(pane(page).getByLabel('Latest input delivery')).toContainText('Seen by fixture-codex');
      await expect(pane(page).getByRole('article', { name: 'Message from fixture-codex', exact: true }).getByRole('button', { name: 'Edit', exact: true })).toHaveCount(0);
      await own.getByRole('button', { name: 'Edit', exact: true }).click();
      const editor = own.getByRole('textbox', { name: 'Edit message', exact: true });
      await expect(editor).toHaveValue('Alpha plan');
      await editor.fill('Alpha plan, corrected');
      await editor.press('Control+Enter');
      await expect(own.locator('.prose').first()).toHaveText('Alpha plan, corrected');
      await expect(own.getByText('Edited', { exact: true })).toBeVisible();
      await expect(own.getByText('Alpha plan', { exact: true })).toBeHidden();
      await own.getByText('Original · edited').click();
      await expect(own.getByText('Alpha plan', { exact: true })).toBeVisible();
      await page.screenshot({ path: info.outputPath(`edited-${name}.png`) });

      const view = f.show(); const now = view.comments.find(c => c.id === original.id)!;
      expect(now.body).toBe('Alpha plan, corrected');
      expect(now.amended!.original).toBe('Alpha plan');
      expect(now.source).toEqual(original.source);
      expect(now.acknowledged_by, 'the receiver holds the earlier text').toEqual([]);
      expect(view.delivery.pending.filter(p => p.thread === original.thread)).toEqual([{ thread: original.thread, session: 'fixture-codex', count: 1 }]);
      await expect(pane(page).getByLabel('Latest input delivery')).toContainText('Not sent: AC_OVERLORD is not set');
      await expect(page.getByRole('button', { name: 'Open conversation: Alpha plan, corrected', exact: true })).toBeVisible();

      await expect(f.apply('fixture-codex', { operation: 'amend', thread: original.thread, comment: original.id, body: 'Taken over' })).rejects.toThrow();
      expect(f.show().comments.find(c => c.id === original.id)!.body).toBe('Alpha plan, corrected');
      await page.reload();
      await expect(own.locator('.prose').first()).toHaveText('Alpha plan, corrected');
      await expect(own.getByText('Edited', { exact: true })).toBeVisible();
    } finally { await f.close(); }
  });
}
