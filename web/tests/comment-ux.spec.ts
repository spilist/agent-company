import { test, expect } from '@playwright/test';
import { Fixture, nextPoll, pauseClock, wake } from './workspace-fixture.ts';
import { kept, message, onScreen, open, pane, send, shot, sizes, started } from './comment-fixture.ts';

const [name, width, height, touch] = sizes[2];

test.describe(name, () => {
  test.use({ viewport: { width, height }, hasTouch: touch });

  test('messages written on several post-its are kept by the workspace, show and change in a second browser, and leave together', async ({ page, browser }, info) => {
    test.setTimeout(60000);
    await page.clock.install();
    const f = await started(page);
    const other = await browser.newContext({ viewport: { width, height }, hasTouch: touch });
    try {
      const posted = (await f.state()).comments.length;
      await open(page, 'Alpha plan');
      await message(page).fill('Alpha note');
      await message(page).press('Control+Enter');
      await expect(kept(page)).toContainText('Written; not sent');
      await expect(kept(page)).toContainText('Alpha note');
      await expect(message(page)).toHaveValue('');
      await message(page).fill('Alpha extra');
      await message(page).press('Meta+Enter');
      await expect(kept(page)).toHaveCount(2);
      await kept(page).nth(1).getByRole('button', { name: 'Delete', exact: true }).click();
      await expect(kept(page)).toHaveCount(1);
      await pane(page).getByRole('button', { name: 'Undo delete', exact: true }).click();
      await expect(kept(page).nth(1)).toContainText('Alpha extra');
      await expect(pane(page).getByRole('button', { name: 'Undo delete', exact: true })).toHaveCount(0);
      await kept(page).nth(1).getByRole('button', { name: 'Delete', exact: true }).click();
      await expect(kept(page)).toHaveCount(1);
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();

      await open(page, 'Beta plan');
      await message(page).fill('Beta nite');
      await pane(page).getByRole('button', { name: 'Write', exact: true }).click();
      await kept(page).getByRole('button', { name: 'Edit', exact: true }).click();
      await pane(page).getByRole('textbox', { name: 'Edit written message', exact: true }).fill('Beta note');
      await kept(page).getByRole('button', { name: 'Save', exact: true }).click();
      await expect(kept(page)).toContainText('Beta note');
      await expect(send(page), 'the button says how much it sends and where from').toHaveAccessibleDescription(/Send 2.*1 on other post-its/);
      await message(page).fill('typed');
      await expect(send(page)).toHaveAccessibleDescription(/Send 3.*1 on other post-its/);
      await message(page).fill('');
      await shot(page, info, `${name}-written-and-buttons`);
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();

      const fresh = await f.fresh(page);
      await fresh.getByRole('textbox', { name: 'New post-it', exact: true }).fill('Gamma plan');
      await fresh.getByRole('button', { name: 'Write', exact: true }).click();
      await expect(fresh.getByRole('group', { name: 'Written message', exact: true })).toContainText('Gamma plan');
      const view = await f.state();
      expect(view.comments.length, 'nothing has been sent').toBe(posted);
      expect(view.drafts!.map(d => d.command.body)).toEqual(['Alpha note', 'Beta note', 'Gamma plan']);
      expect(view.threads.map(t => t.coverage.count), 'a draft is no message of its conversation').toEqual([1, 1]);

      const second = await other.newPage();
      await f.connect(second);
      await f.zoom(second);
      await expect(second.locator('[data-thread] .kept')).toHaveText(['1 written; not sent', '1 written; not sent']);
      await expect(second.getByRole('form', { name: 'New post-it composer', exact: true })).toContainText('Gamma plan');
      await shot(second, info, `${name}-second-browser-board`);
      await open(second, 'Beta plan');
      await kept(second).getByRole('button', { name: 'Edit', exact: true }).click();
      await pane(second).getByRole('textbox', { name: 'Edit written message', exact: true }).fill('Beta note, finished on the other device');
      await kept(second).getByRole('button', { name: 'Save', exact: true }).click();
      await expect(kept(second)).toContainText('Beta note, finished on the other device');
      await nextPoll(page);
      await open(page, 'Beta plan');
      await expect(kept(page), 'the first browser reads the change').toContainText('Beta note, finished on the other device');
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();

      await expect(page.getByRole('button', { name: 'Send 3 written', exact: true })).toBeVisible();
      await shot(page, info, `${name}-board-written-counts`);
      await send(second).click();
      await expect(kept(second)).toHaveCount(0);
      await expect.poll(async () => (await f.state()).comments.slice(posted).map(c => c.body)).toEqual(['Alpha note', 'Beta note, finished on the other device', 'Gamma plan']);
      expect((await f.state()).drafts).toEqual([]);
      await nextPoll(page);
      await expect(page.locator('[data-thread] .kept'), 'what the other browser sent is no longer written here').toHaveCount(0);
      const alpha = (await f.state()).comments.find(c => c.body === 'Alpha plan')!.thread;
      expect((await f.state()).comments.find(c => c.body === 'Alpha note')!.thread).toBe(alpha);
      await expect(page.getByRole('button', { name: 'Open conversation: Gamma plan', exact: true })).toBeVisible();

      await open(page, 'Alpha plan');
      await expect(send(page)).toBeDisabled();
      await expect(send(page)).toHaveAttribute('aria-label', 'Send');
      await message(page).fill('Alpha held');
      await message(page).press('Control+Enter');
      await message(page).fill('Alpha last');
      await message(page).press('Control+Shift+Enter');
      await expect.poll(async () => (await f.state()).comments.slice(-2).map(c => c.body)).toEqual(['Alpha held', 'Alpha last']);
      await expect(kept(page)).toHaveCount(0);
      await message(page).fill('Alpha page key');
      // The server can show Alpha last before this browser has its receipt.
      await expect(send(page)).toBeEnabled();
      const draft = Promise.withResolvers<void>();
      await page.route('**/api/drafts/**', async route => { await draft.promise; await route.continue(); }, { times: 1 });
      try {
        await message(page).press('Control+Enter');
        await expect(pane(page).getByRole('group', { name: 'Message being written' })).toContainText('Alpha page key');
        await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
        await page.locator('body').press('Control+Shift+Enter');
      } finally { draft.resolve(); }
      await expect.poll(async () => (await f.state()).comments.slice(-3).map(c => c.body)).toEqual(['Alpha held', 'Alpha last', 'Alpha page key']);
    } finally { await other.close(); await f.close(); }
  });

  test('an open edit is sent as edited, every save key saves a sent message and Escape leaves the edit, not the conversation', async ({ page }) => {
    const f = await started(page);
    try {
      const alpha = (await f.state()).comments.find(c => c.body === 'Alpha plan')!;
      const beta = (await f.state()).comments.find(c => c.body === 'Beta plan')!;
      await f.keep('commander', 'held-in-beta', 0, { operation: 'comment', thread: beta.thread, body: 'Beta held for later' });
      await open(page, 'Alpha plan');
      const own = pane(page).getByRole('article', { name: 'Message from You', exact: true });
      await own.getByRole('button', { name: 'Edit', exact: true }).click();
      const editor = own.getByRole('textbox', { name: 'Edit message', exact: true });
      await editor.fill('Alpha plan, dropped');
      await editor.press('Escape');
      await expect(pane(page), 'Escape left the edit only').toBeVisible();
      await expect(own.locator('.prose').first()).toHaveText('Alpha plan');
      await own.getByRole('button', { name: 'Edit', exact: true }).click();
      await editor.fill('Alpha plan, saved by the send key');
      await editor.press('Control+Shift+Enter');
      await expect(own.locator('.prose').first()).toHaveText('Alpha plan, saved by the send key');
      await expect.poll(async () => (await f.state()).comments.find(c => c.id === alpha.id)!.body).toBe('Alpha plan, saved by the send key');
      expect((await f.state()).drafts!.map(d => d.id), 'saving an edit sends nothing written elsewhere').toEqual(['held-in-beta']);

      await message(page).fill('Alpha nite');
      await message(page).press('Control+Enter');
      await kept(page).getByRole('button', { name: 'Edit', exact: true }).click();
      const revision = pane(page).getByRole('textbox', { name: 'Edit written message', exact: true });
      await revision.fill('Dropped by Escape');
      await revision.press('Escape');
      await expect(revision).toHaveCount(0);
      await expect(pane(page)).toBeVisible();
      await expect(kept(page)).toContainText('Alpha nite');
      await kept(page).getByRole('button', { name: 'Edit', exact: true }).click();
      await revision.fill('  ');
      await expect(kept(page).getByRole('button', { name: 'Save', exact: true })).toBeDisabled();
      await revision.press('Control+Enter');
      await expect(revision, 'an emptied edit stays open').toBeVisible();
      await expect(page.getByRole('status'), 'and nothing is asked of the workspace').toHaveCount(0);
      expect((await f.state()).drafts!.map(d => d.command.body), 'and deletes nothing').toEqual(['Beta held for later', 'Alpha nite']);
      const posted = (await f.state()).comments.length;
      await revision.fill('Alpha note, edited and not yet saved');
      await expect(send(page), 'what leaves is counted first: this edit and the one written on Beta').toHaveAccessibleDescription(/Send 2.*1 on other post-its/);
      await send(page).click();
      await expect.poll(async () => (await f.state()).comments.slice(posted).map(c => [c.thread, c.body])).toEqual([
        [beta.thread, 'Beta held for later'],
        [alpha.thread, 'Alpha note, edited and not yet saved'],
      ]);
      expect((await f.state()).drafts).toEqual([]);
    } finally { await f.close(); }
  });

  test('a sent message is corrected in place by its author alone and its receiver is owed the correction', async ({ page }, info) => {
    await page.clock.install();
    const f = await started(page);
    try {
      const original = (await f.state()).comments.find(c => c.body === 'Alpha plan')!;
      await f.apply('fixture-codex', { operation: 'comment', thread: original.thread, body: 'An agent reply' });
      await f.read('fixture-codex', original);
      await nextPoll(page);
      await open(page, 'Alpha plan');
      const own = pane(page).getByRole('article', { name: 'Message from You', exact: true });
      await expect(pane(page).getByLabel('Latest input delivery')).toContainText('Seen by fixture-codex');
      await expect(pane(page).getByRole('article', { name: 'Message from fixture-codex', exact: true }).getByRole('button', { name: 'Edit', exact: true })).toHaveCount(0);
      const amends: unknown[] = [];
      page.on('request', request => { if (request.url().endsWith('/api/commands')) amends.push(request.postDataJSON()); });
      await own.getByRole('button', { name: 'Edit', exact: true }).click();
      const editor = own.getByRole('textbox', { name: 'Edit message', exact: true });
      await expect(editor).toHaveValue('Alpha plan');
      await editor.fill('   ');
      await expect(own.getByRole('button', { name: 'Save edit', exact: true })).toBeDisabled();
      await editor.press('Control+Enter');
      await expect(editor, 'a blank edit stays open').toBeVisible();
      await editor.fill('Alpha plan');
      await own.getByRole('button', { name: 'Save edit', exact: true }).click();
      expect(amends, 'neither a blank nor an unchanged text is sent').toEqual([]);
      await own.getByRole('button', { name: 'Edit', exact: true }).click();
      await editor.fill('Alpha plan, corrected');
      await editor.press('Control+Enter');
      await expect(own.locator('.prose').first()).toHaveText('Alpha plan, corrected');
      expect(amends).toHaveLength(1);
      await expect(own.getByText('Edited', { exact: true })).toBeVisible();
      await expect(own.getByText('Alpha plan', { exact: true })).toBeHidden();
      await own.getByText('Original · edited').click();
      await expect(own.getByText('Alpha plan', { exact: true })).toBeVisible();
      await shot(page, info, `${name}-edited-with-original`);

      const view = await f.state(); const now = view.comments.find(c => c.id === original.id)!;
      expect(now.body).toBe('Alpha plan, corrected');
      expect(now.amended!.original).toBe('Alpha plan');
      expect(now.source).toEqual(original.source);
      expect(now.acknowledged_by, 'the receiver holds the earlier text').toEqual([]);
      expect(view.delivery.pending.filter(p => p.thread === original.thread), 'the full read carries the one pending original at its latest text and digest, so the earlier reading no longer counts').toEqual([{
        thread: original.thread, session: 'fixture-codex', count: 1, commander: [original.id],
        messages: [{ id: original.id, actor: original.actor, recorded_at: original.recorded_at, body: 'Alpha plan, corrected', digest: now.amended!.digest, amended_at: now.amended!.at }],
      }]);
      const status = pane(page).getByLabel('Latest input delivery');
      await expect(status, 'the workspace delivers; only the author sends').toContainText('Not delivered: AC_OVERLORD is not set');
      await expect(status).not.toContainText(/not sent/i);
      await expect(page.getByRole('button', { name: 'Open conversation: Alpha plan, corrected', exact: true })).toBeVisible();

      await expect(f.apply('fixture-codex', { operation: 'amend', thread: original.thread, comment: original.id, body: 'Taken over' })).rejects.toThrow();
      expect((await f.state()).comments.find(c => c.id === original.id)!.body).toBe('Alpha plan, corrected');
      await page.reload();
      await expect(own.locator('.prose').first()).toHaveText('Alpha plan, corrected');
      await expect(own.getByText('Edited', { exact: true })).toBeVisible();

      await f.apply('fixture-codex', { operation: 'comment', thread: original.thread, body: 'Answer to the original text.', in_reply_to: original.id, reply_digest: original.source.snapshot });
      await f.apply('fixture-codex', { operation: 'comment', thread: original.thread, body: 'Legacy answer without a digest.', in_reply_to: original.id });
      await f.apply('fixture-codex', { operation: 'promise', thread: original.thread, source: original.id, reply_digest: original.source.snapshot, body: 'Promise for the original text.', deadline: '2099-01-01T00:00:00Z' });
      expect((await f.state()).owed_replies?.some(o => o.comment === original.id && o.body === now.body)).toBe(true);
      await f.apply('fixture-codex', { operation: 'comment', thread: original.thread, body: 'Untargeted legacy answer.' });
      await page.reload();
      const stale = pane(page).getByRole('article', { name: 'Message from fixture-codex', exact: true }).filter({ hasText: 'Answer to the original text.' });
      await expect(stale.getByText('Earlier text', { exact: true })).toBeVisible();
      const legacy = pane(page).getByRole('article', { name: 'Message from fixture-codex', exact: true }).filter({ hasText: 'Legacy answer without a digest.' });
      await expect(legacy.getByText('Earlier text', { exact: true })).toBeVisible();
      const untargeted = pane(page).getByRole('article', { name: 'Message from fixture-codex', exact: true }).filter({ hasText: 'Untargeted legacy answer.' });
      await expect(untargeted.getByText('Earlier text', { exact: true })).toBeVisible();
      await expect(own.locator('.outcome-badge')).toHaveAttribute('data-outcome', 'none');
      await expect(own.locator('.outcome-badge')).toHaveText('No outcome yet');
      const earlierOutcomes = own.locator('[data-outcome-detail="answered"]');
      await expect(earlierOutcomes).toHaveCount(3);
      for (const outcome of await earlierOutcomes.all()) {
        await expect(outcome).toHaveAttribute('data-current', 'false');
        await expect(outcome).toContainText('Earlier text');
      }
      await page.getByRole('button', { name: 'Recent', exact: true }).click();
      const recent = page.getByRole('region', { name: 'Recent conversations' });
      await expect(recent.locator(`[data-recent="${original.thread}"]`)).toContainText('No outcome yet');
      await expect(recent.locator(`[data-recent="${original.thread}"]`)).not.toContainText('Answer to the original text.');
      await expect(recent.locator(`[data-recent="${original.thread}"]`)).not.toContainText('Legacy answer without a digest.');
      await expect(recent.locator(`[data-recent="${original.thread}"]`)).not.toContainText('Untargeted legacy answer.');
      await expect(recent.locator(`[data-recent="${original.thread}"]`)).toContainText('Alpha plan, corrected');
      const thread = original.thread;
      const card = recent.locator(`[data-recent="${thread}"]`);
      await f.apply('commander', { operation: 'comment', thread, body: 'Separate follow-up' });
      const follow = (await f.state()).comments.find(c => c.body === 'Separate follow-up')!;
      await nextPoll(page);
      await expect(card).toContainText(follow.body);
      await expect(card.locator('.response')).toHaveCount(0);
      await page.reload();
      await expect(untargeted.getByText('Earlier text', { exact: true })).toBeVisible();
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Answer to corrected A', in_reply_to: now.id, reply_digest: now.amended!.digest });
      await page.reload();
      await page.getByRole('button', { name: 'Recent', exact: true }).click();
      await expect(card).toContainText(follow.body);
      const followRow = card.locator('.said').filter({ hasText: follow.body });
      await expect(followRow.locator('.response')).toHaveCount(0);
      await expect(card.locator('.said').filter({ hasText: now.body }).locator('.response')).toContainText('Answer to corrected A');
      expect((await f.state()).owed_replies?.some(o => o.comment === follow.id)).toBe(true);
      const note = await f.apply('fixture-claude', { operation: 'comment', thread, body: 'Peer observation' });
      await f.apply('fixture-codex', { operation: 'message_outcome', thread, source: follow.id, kind: 'answered', reference: note.key });
      await nextPoll(page);
      await expect(pane(page).locator('[data-current=false]').filter({ hasText: 'Peer observation' })).toContainText('Not the assigned responder');
      expect((await f.state()).owed_replies?.some(o => o.comment === follow.id)).toBe(true);
      await expect(followRow).toContainText('No outcome yet');
      await expect(followRow.locator('.response')).toHaveCount(0);
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Answer to B', in_reply_to: follow.id, reply_digest: follow.source.snapshot });
      await f.apply('fixture-claude', { operation: 'comment', thread, body: 'Unrelated peer note' });
      await page.setViewportSize({ width: 390, height: 844 });
      await page.reload();
      await expect(untargeted.getByText('Earlier text', { exact: true })).toBeVisible();
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
      await page.getByRole('button', { name: 'Recent', exact: true }).click();
      await expect(followRow.locator('.response')).toContainText('Answer to B');
      await shot(page, info, 'p390-source-replies');
    } finally { await f.close(); }
  });
});

test('a key that ends an input-method composition writes and sends nothing, in an input and page-wide', async ({ page }) => {
  const f = await started(page);
  try {
    const posted = (await f.state()).comments.length;
    await open(page, 'Alpha plan');
    await message(page).fill('한글 조합 중');
    const composing = (el: Element, [shift, legacy]: boolean[]) => { const e = new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, shiftKey: shift, isComposing: !legacy, bubbles: true, cancelable: true }); if (legacy) Object.defineProperty(e, 'keyCode', { value: 229 }); return el.dispatchEvent(e); };
    for (const legacy of [false, true]) for (const shift of [false, true]) expect(await message(page).evaluate(composing, [shift, legacy]), 'the key is left to the input method').toBe(true);
    await expect(kept(page)).toHaveCount(0);
    await expect(message(page)).toHaveValue('한글 조합 중');
    await message(page).press('Control+Enter');
    await expect(kept(page)).toHaveCount(1);
    for (const legacy of [false, true]) expect(await page.locator('body').evaluate(composing, [true, legacy])).toBe(true);
    await page.waitForTimeout(500);
    expect((await f.state()).comments.length, 'nothing was sent while composing').toBe(posted);
    expect((await f.state()).drafts).toHaveLength(1);
    await page.locator('body').press('Control+Shift+Enter');
    await expect.poll(async () => (await f.state()).comments.at(-1)!.body).toBe('한글 조합 중');
  } finally { await f.close(); }
});

test('a refused message stays written while the rest leave, and text that cannot be kept stays in its input', async ({ page }) => {
  const f = await started(page);
  try {
    const posted = (await f.state()).comments.length;
    const thread = (await f.state()).comments.find(c => c.body === 'Alpha plan')!.thread;
    for (const body of ['First', 'Second', 'Third']) await f.keep('commander', `draft-${body}`, 0, { operation: 'comment', thread, body });
    await open(page, 'Alpha plan');
    await expect(kept(page)).toHaveCount(3);
    await page.route('**/api/commands', route => route.request().postDataJSON().key === 'draft-First' ? route.fulfill({ status: 409, json: { error: 'Refused for the test.' } }) : route.continue());
    await send(page).click();
    await expect.poll(async () => (await f.state()).comments.slice(posted).map(c => c.body)).toEqual(['Second', 'Third']);
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toContainText('First');
    expect((await f.state()).drafts!.map(d => d.id)).toEqual(['draft-First']);

    await page.route('**/api/drafts/**', route => route.abort('failed'));
    await message(page).fill('Typed while the workspace is away');
    await pane(page).getByRole('button', { name: 'Write', exact: true }).click();
    await expect(page.getByRole('status').filter({ hasText: 'The written message was not kept; it is still in its input.' })).toBeVisible();
    await expect(message(page)).toHaveValue('Typed while the workspace is away');
    await expect(kept(page)).toHaveCount(1);
  } finally { await f.close(); }
});

test('a draft kept elsewhere by the same identity appears without a reload, and another identity\'s draft never does', async ({ page }) => {
  const f = await started(page);
  try {
    const thread = (await f.state()).comments.find(c => c.body === 'Alpha plan')!.thread;
    await f.keep('fixture-codex', 'theirs', 0, { operation: 'comment', thread, body: 'An agent draft' });
    await f.keep('commander', 'mine', 0, { operation: 'comment', thread, body: 'Mine, from the phone' });
    await expect(page.locator('[data-thread] .kept')).toHaveText(['1 written; not sent']);
    await open(page, 'Alpha plan');
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toContainText('Mine, from the phone');
    await expect(page.getByText('An agent draft')).toHaveCount(0);
    expect((await f.state()).drafts!.map(d => d.id)).toEqual(['mine']);
    await f.keep('commander', 'mine', 1, { operation: 'comment', thread, body: 'Mine, changed under the page' });
    await kept(page).getByRole('button', { name: 'Delete', exact: true }).click();
    await expect(page.getByRole('status').filter({ hasText: 'The draft changed elsewhere' }), 'a stale change is refused and said').toBeVisible();
    await expect(kept(page)).toContainText('Mine, changed under the page');
  } finally { await f.close(); }
});

test('a draft kept elsewhere is counted and leaves even when a board read spans this page writing its own', async ({ page }) => {
  const f = await started(page);
  const asked = Promise.withResolvers<void>(), answer = Promise.withResolvers<void>(), again = Promise.withResolvers<void>(), later = Promise.withResolvers<void>();
  try {
    const beta = (await f.state()).comments.find(c => c.body === 'Beta plan')!.thread;
    await open(page, 'Alpha plan');
    await page.route('**/api/state', async route => { asked.resolve(); await answer.promise; await route.fulfill({ response: await route.fetch() }); }, { times: 1 });
    await asked.promise;
    await f.keep('commander', 'held-in-beta', 0, { operation: 'comment', thread: beta, body: 'Beta held for later' });
    await message(page).fill('Alpha note');
    await message(page).press('Control+Enter');
    await expect(kept(page)).toContainText('Alpha note');
    answer.resolve();
    await expect(send(page), 'the read that began before this draft is followed by one that counts both').toHaveAccessibleDescription(/Send 2.*1 on other post-its/);
    await send(page).click();
    await expect.poll(async () => (await f.state()).comments.slice(-2).map(c => c.body)).toEqual(['Beta held for later', 'Alpha note']);
    expect((await f.state()).drafts).toEqual([]);

    await page.route('**/api/state', async route => { again.resolve(); await later.promise; await route.fulfill({ response: await route.fetch() }); }, { times: 1 });
    await again.promise;
    await f.keep('commander', 'beta-unseen', 0, { operation: 'comment', thread: beta, body: 'Beta written while Alpha leaves' });
    await message(page).fill('Alpha last');
    await expect(send(page), 'the count shown is what leaves').toHaveAccessibleDescription(/^Send 1 ·/);
    await send(page).click();
    await expect.poll(async () => (await f.state()).comments.at(-1)!.body).toBe('Alpha last');
    expect((await f.state()).drafts!.map(d => d.command.body), 'and the workspace keeps what was written elsewhere').toEqual(['Beta written while Alpha leaves']);
    later.resolve();
    await message(page).fill('Alpha after');
    await expect(send(page), 'the read across the send is followed by one that counts it').toHaveAccessibleDescription(/Send 2.*1 on other post-its/);
  } finally { answer.resolve(); later.resolve(); await f.closeRouted(page); }
});

test('a message that answers a question offers no edit', async ({ page }) => {
  const f = await started(page, ['Alpha plan']);
  try {
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    const asked = await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which boundary?', options: [], respondent: 'commander', affects: [], supersedes: null });
    await f.apply('commander', { operation: 'answer', thread, question: asked.key, basis: asked.result.response_basis, body: 'The whole first use' });
    await open(page, 'Alpha plan');
    const mine = pane(page).getByRole('article', { name: 'Message from You', exact: true });
    await expect(mine).toHaveCount(2);
    await expect(mine.filter({ hasText: 'Alpha plan' }).getByRole('button', { name: 'Edit', exact: true })).toBeVisible();
    await expect(mine.filter({ hasText: 'The whole first use' }).getByRole('button', { name: 'Edit', exact: true })).toHaveCount(0);
    expect(await onScreen(page, message(page))).toBe(true);
  } finally { await f.close(); }
});

test('touch edits use Overlord keyboard, commit Korean composition and discard cancelled changes', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  const page = await context.newPage();
  await page.addInitScript(() => localStorage.setItem('overlord:vkb:lang', 'ko'));
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const own = pane(page).getByRole('article', { name: 'Message from You', exact: true });
    await own.getByRole('button', { name: 'Edit', exact: true }).tap();
    const editor = own.getByRole('textbox', { name: 'Edit message', exact: true });
    await editor.fill(''); await editor.tap();
    const keyboard = page.getByRole('group', { name: 'Virtual keyboard' });
    await keyboard.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await keyboard.getByRole('button', { name: 'ㅏ', exact: true }).tap();
    await own.getByRole('button', { name: 'Save edit', exact: true }).tap();
    await expect(own.locator('.prose').first()).toHaveText('하');
    await own.getByRole('button', { name: 'Edit', exact: true }).tap();
    await editor.tap();
    await keyboard.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await own.getByRole('button', { name: 'Cancel', exact: true }).tap();
    await expect(own.locator('.prose').first()).toHaveText('하');

    await message(page).fill('Written');
    await pane(page).getByRole('button', { name: 'Write', exact: true }).tap();
    await kept(page).getByRole('button', { name: 'Edit', exact: true }).tap();
    const draft = kept(page).getByRole('textbox', { name: 'Edit written message', exact: true });
    await draft.fill(''); await draft.tap();
    await keyboard.getByRole('button', { name: 'ㅎ', exact: true }).tap();
    await keyboard.getByRole('button', { name: 'ㅏ', exact: true }).tap();
    await kept(page).getByRole('button', { name: 'Save', exact: true }).tap();
    await expect(kept(page)).toContainText('하');
    expect((await f.state()).drafts!.at(-1)!.command.body).toBe('하');
  } finally { await context.close(); await f.close(); }
});

test('a peer decline keeps its reason and settles only that exact text', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const thread = await f.say(page, 'Commander request');
    await f.enroll();
    const peer = await f.apply('fixture-claude', { operation: 'comment', thread, body: 'Peer request', request_reply: true });
    const request = (await f.state()).comments.find(c => c.id === peer.key)!;
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Cannot do this.', in_reply_to: peer.key, reply_digest: request.amended?.digest ?? request.source.snapshot, outcome: 'declined', reason: 'Not applicable.' });
    expect((await f.state()).owed_replies!.some(o => o.comment === peer.key)).toBe(false);
    await page.reload();
    const peerArticle = pane(page).getByRole('article').filter({ hasText: 'Peer request' });
    await expect(peerArticle).toContainText('Declined');
    await expect(peerArticle).toContainText('Not applicable.');
  } finally { await f.close(); }
});

test('an exact peer answer stays current without answering the commander', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const thread = await f.say(page, 'Commander request');
    await f.enroll();
    const peer = await f.apply('fixture-claude', { operation: 'comment', thread, body: 'Peer request', request_reply: true });
    await f.apply('fixture-claude', { operation: 'amend', thread, comment: peer.key, body: 'Edited peer request' });
    const edited = (await f.state()).comments.find(c => c.id === peer.key)!;
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Verified.', in_reply_to: edited.id, reply_digest: edited.amended!.digest });
    await page.reload();
    const verified = pane(page).getByRole('article').filter({ has: page.locator('p.prose', { hasText: 'Verified.' }) });
    await expect(verified).toBeVisible();
    await expect(verified).not.toContainText('Earlier text');
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await page.getByRole('button', { name: 'Recent', exact: true }).click();
    const card = page.locator(`[data-recent="${thread}"]`);
    await expect(card).toContainText('Commander request');
    await expect(card).not.toContainText('Verified.');
  } finally { await f.close(); }
});

test('another session corrects a middle message on the mounted board and while it is closed', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Review text', session: 'fixture-codex' })).result.thread as string;
    const post = (body: string) => f.apply('fixture-codex', { operation: 'comment', thread, body });
    await post('Second row');
    await post('Middle version one');
    await post('x'.repeat(40_000));
    await post('End row');
    const messages = (await f.state()).comments;
    const amend = (text: string, body: string) => f.apply('fixture-codex', { operation: 'amend', thread, comment: messages.find(row => row.body === text)!.id, body });
    await pauseClock(page);
    await f.openAuthenticated(page, '/agent-company/other');
    await open(page, 'Review text');
    const shown = (text: string) => pane(page).getByText(text, { exact: true });
    await expect(shown('Middle version one')).toBeVisible();
    await amend('Middle version one', 'Middle version two');
    await post('New visible reply');
    await nextPoll(page);
    await expect(shown('New visible reply')).toBeVisible();
    await expect(shown('Middle version two')).toBeVisible();
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await post('Closed reply A');
    await post('z'.repeat(40_000));
    await post('Closed reply C');
    await amend('Middle version one', 'Middle version three');
    await amend('End row', 'Newer preview edit');
    const closed = page.waitForResponse(r => r.url().endsWith('/api/state') && r.request().headers()['ac-refresh'] === '1' && !r.request().headers()['ac-thread'] && r.status() === 200);
    await wake(page);
    await (await closed).finished();
    await open(page, 'Review text');
    await expect(shown('Closed reply A')).toBeVisible();
    await expect(shown('Closed reply C')).toBeVisible();
    await expect(shown('Middle version three')).toBeVisible();
    await expect(shown('Newer preview edit')).toBeVisible();
    await expect(shown('Middle version two')).toHaveCount(0);
  } finally { await f.close(); }
});

test('a 40,000-character commander message stays full after refresh and its edit saves 40,001', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Long message screen', session: 'fixture-codex' })).result.thread as string;
    await pauseClock(page);
    await f.openAuthenticated(page, '/agent-company/other');
    await open(page, 'Long message screen');
    const long = 'a'.repeat(40_000);
    await f.apply('commander', { operation: 'comment', thread, body: long });
    const commentId = (await f.state()).comments.find(c => c.body === long)!.id;
    await nextPoll(page);
    const article = pane(page).getByRole('article', { name: 'Message from You', exact: true }).last();
    await expect.poll(async () => (await article.locator('.prose').first().textContent())?.length ?? 0).toBe(40_000);
    await expect(article).not.toHaveAttribute('data-preview');
    await article.getByRole('button', { name: 'Edit', exact: true }).click();
    const editor = article.getByRole('textbox', { name: 'Edit message', exact: true });
    await expect.poll(async () => (await editor.inputValue()).length).toBe(40_000);
    await editor.fill(long + 'b');
    await article.getByRole('button', { name: 'Save edit', exact: true }).click();
    await expect.poll(async () => {
      const view = await f.state();
      const row = view.comments.find(c => c.id === thread || c.body.startsWith(long));
      return row ? [row.body.length, row.amended?.original.length] : [0, 0];
    }).toEqual([40_001, 40_000]);
    const stored = await f.state();
    const row = stored.comments.find(c => c.amended)!.amended!;
    expect(row.original).toBe(long);
    await expect.poll(async () => (await article.locator('.prose').first().textContent())?.length ?? 0).toBe(40_001);
    await article.getByRole('button', { name: 'Edit', exact: true }).click();
    const staleEditor = article.getByRole('textbox', { name: 'Edit message', exact: true });
    await expect.poll(async () => (await staleEditor.inputValue()).length).toBe(40_001);
    await f.apply('commander', { operation: 'amend', thread, comment: commentId, body: long + 'zz' });
    await nextPoll(page);
    await expect(article.getByRole('button', { name: 'Save edit', exact: true })).toBeDisabled();
    await expect(article.getByText('The message changed or is still loading; reopen it before saving.', { exact: true })).toBeVisible();
    const latest = (await f.state()).comments.find(c => c.id === commentId)!;
    expect(latest.body.length).toBe(40_002);
    await article.getByRole('button', { name: 'Cancel', exact: true }).click();
    await expect.poll(async () => (await article.locator('.prose').first().textContent())?.length ?? 0).toBe(40_002);
  } finally { await f.close(); }
});

test('a closed preview is not editable as full text until its full row arrives', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Preview guard screen', session: 'fixture-codex' })).result.thread as string;
    await pauseClock(page);
    await f.openAuthenticated(page, '/agent-company/other');
    await open(page, 'Preview guard screen');
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    const long = 'c'.repeat(40_000);
    await f.apply('commander', { operation: 'comment', thread, body: long });
    const closed = page.waitForResponse(r => r.url().endsWith('/api/state') && r.request().headers()['ac-refresh'] === '1' && !r.request().headers()['ac-thread'] && r.status() === 200);
    await nextPoll(page);
    await (await closed).finished();
    const gate = Promise.withResolvers<void>();
    let held = true;
    await page.route('**/api/state*', async route => {
      if (held && route.request().headers()['ac-thread']) { held = false; await gate.promise; }
      await route.continue();
    });
    try {
      await open(page, 'Preview guard screen');
      const article = pane(page).getByRole('article', { name: 'Message from You', exact: true }).last();
      await expect(article).toHaveAttribute('data-preview', 'true');
      await expect(article.getByRole('button', { name: 'Edit', exact: true })).toHaveCount(0);
    } finally { gate.resolve(); }
    const article = pane(page).getByRole('article', { name: 'Message from You', exact: true }).last();
    await expect.poll(async () => (await article.locator('.prose').first().textContent())?.length ?? 0).toBe(40_000);
    await expect(article.getByRole('button', { name: 'Edit', exact: true })).toBeVisible();
    await expect(article).not.toHaveAttribute('data-preview');
  } finally { await f.close(); }
});
