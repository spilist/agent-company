import { test, expect } from '@playwright/test';
import { createHash, randomBytes } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { DatabaseSync } from 'node:sqlite';
import { covers, heldBy, lacking } from '../src/boardScope.ts';
import { mergeScreen, screenHeaders, workspaceAccessKey, type Workspace } from '../src/workspace.ts';
import { join } from 'node:path';
import { stood } from './comment-fixture.ts';
import { Fixture, wake } from './workspace-fixture.ts';

test('ordinary text and images become distinct post-its, source-linked work and several stable whiteboards', async ({ page }, info) => {
  test.setTimeout(60000);
  const f = new Fixture();
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(e.message));
  try {
    await f.start(); await f.connect(page);
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    const original = '  Make first use work. <script>window.injected=true</script>\nKeep my words.  ';
    const thread = await f.say(page, original);
    expect((await f.state()).journal.tasks).toHaveLength(0);
    expect((await f.state()).comments[0].body).toBe(original);
    const source = (await f.state()).comments[0].source;
    await f.enroll(); await f.frame(thread);
    await expect(page.getByRole('heading', { name: 'First use, without the friction', exact: true }).last()).toBeVisible();
    const goal = await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures under the original standing intent.', source, reason: 'Interpret the original request without changing its words' });
    const task = await f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal.result.object, mission_revision: 1, title: 'Observe the installation journey', requirements: 'Retain the failed caller and verify a meaningful repair.', consumer: 'fixture-claude', session: null });
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'I have linked the goal and will inspect the installation path.' });
    await expect(page.getByText('EARLIER INTERPRETATION · NEW CONTEXT')).toBeVisible();
    await f.frame(thread);
    await (await f.fresh(page)).getByLabel('Attach images', { exact: true }).setInputFiles({ name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') });
    await expect(page.getByRole('button', { name: 'Remove attached image' })).toBeVisible();
    const sibling = await f.say(page, 'A separate installation observation with an attachment.');
    expect(sibling).not.toBe(thread);
    await expect(page.getByAltText('Attached to this message')).toBeVisible();
    expect((await f.state()).comments.at(-1)!.images).toHaveLength(1);
    const before = (await f.thread(thread)).basis;
    await f.reply(page, 'This correction belongs only to the second conversation.');
    expect((await f.thread(thread)).basis).toEqual(before);
    expect((await f.state()).journal.tasks).toHaveLength(1);
    expect((await f.state()).journal.tasks[0].id).toBe(task.result.object);
    expect((await f.state()).journal.missions[0].revisions[0].source).toEqual(source);
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    const board = page.getByRole('region', { name: 'Everything else whiteboard', exact: true });
    await expect(board.locator('[data-thread]')).toHaveCount(2);
    await f.zoom(page);
    const note = board.locator(`[data-thread="${thread}"]`);
    const handle = note.getByRole('button', { name: /^Move / });
    const start = (await handle.boundingBox())!;
    await page.mouse.move(start.x + start.width / 2, start.y + start.height / 2);
    await page.mouse.down(); await page.mouse.move(start.x + 35, start.y + 45, { steps: 8 }); await page.mouse.up();
    const arranged = await note.getAttribute('style');
    await page.reload();
    await expect(page.locator(`[data-thread="${thread}"]`)).toHaveAttribute('style', arranged!);
    await expect(page.locator('.note .summary').first()).toBeVisible();
    for (const width of [1440,390]) {
      await page.setViewportSize({ width, height: 1000 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      await page.screenshot({ path: info.outputPath(`conversation-boards-${width}.png`), fullPage: true });
    }
    await page.locator(`[data-thread="${thread}"] .note-content`).click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation' })).toBeVisible();
    expect(await page.evaluate(() => 'injected' in window)).toBe(false);
    expect(errors).toEqual([]);
  } finally { await f.close(); }
});

test('a lost text receipt replays once after reload and drafts survive disconnect and context changes', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture(); const submissions: unknown[] = [];
  page.on('request', request => { if (request.url().endsWith('/api/commands') && request.method() === 'POST') submissions.push(request.postDataJSON()); });
  try {
    await f.start(); await f.connect(page);
    await page.route('**/api/commands', async route => { await route.fetch(); await route.fulfill({ status: 502, body: 'Bad Gateway' }); }, { times: 1 });
    await (await f.fresh(page)).getByRole('textbox', { name: 'New post-it', exact: true }).fill('Retain the ordinary words even when the receipt is lost.');
    await (await f.fresh(page)).getByRole('button', { name: 'Send', exact: true }).click();
    await expect(page.getByRole('group', { name: 'Written message', exact: true })).toContainText('Sending');
    await expect(page.getByRole('button', { name: 'Retry saved submission' })).toBeVisible();
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    await page.getByLabel('Access key', { exact: true }).fill(f.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Retry saved submission' })).toBeEnabled();
    const held = (await f.fresh(page)).getByRole('textbox', { name: 'New post-it', exact: true });
    await held.fill('Held back'); await expect((await f.fresh(page)).getByRole('button', { name: 'Send', exact: true })).toBeDisabled(); await held.fill('');
    await page.clock.install();
    await page.reload();
    await expect(page.getByRole('button', { name: 'Retry saved submission' })).toBeEnabled();
    await page.route('**/api/commands', async route => { expect(await page.getByRole('button', { name: 'Retry saved submission' }).count()).toBe(1); await route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }); }, { times: 1 }); // The notice keeps its place while the page repeats the send, and neither 5xx nor 401 says it was not recorded.
    await page.clock.fastForward(30000);
    await expect.poll(() => submissions.length).toBe(2);
    await expect(page.getByRole('button', { name: 'Retry saved submission' })).toBeEnabled();
    await page.clock.fastForward(30000);
    await expect(page.getByRole('button', { name: 'Retry saved submission' })).toHaveCount(0);
    expect(submissions).toEqual(Array(3).fill(submissions[0]));
    expect((await f.state()).threads).toHaveLength(1); expect((await f.state()).comments).toHaveLength(1); expect((await f.state()).journal.tasks).toHaveLength(0);
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toHaveCount(0);
    await page.getByRole('button', { name: /^Open conversation:/ }).first().click();
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('Keep this thread draft.');
    await f.stop();
    // A short outage stays quiet: the alert needs a missed poll plus 9s of failed ones, so it can take ~15s.
    await expect(page.getByText('Disconnected · showing last observation')).toBeVisible({ timeout: 25000 });
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true })).toBeEnabled();
    await f.restart();
    await expect(page.getByText('Disconnected · showing last observation')).toHaveCount(0, { timeout: 15000 });
    await page.reload();
    await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toHaveValue('Keep this thread draft.');
    await expect((await f.fresh(page)).getByRole('textbox', { name: 'New post-it', exact: true })).toHaveValue('');
    await page.getByRole('button', { name: /^Open conversation:/ }).first().click();
    await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toHaveValue('Keep this thread draft.');
  } finally { await f.close(); }
});

test('bound inline choices remain current across new input between display and answer', async ({ page }) => {
  test.setTimeout(45000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const thread = await f.say(page); await f.enroll();
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which scope is reserved for this observation?', options: ['Installation only','Whole first use'], respondent: 'commander', affects: [], supersedes: null });
    await expect(pane.getByRole('button', { name: 'Installation only', exact: true })).toBeVisible();
    await pane.getByRole('button', { name: 'Answer the decision', exact: true }).click();
    await pane.getByLabel('Your answer', { exact: true }).fill('A more precise written answer.');
    await page.reload();
    await expect(pane.getByLabel('Your answer', { exact: true })).toHaveValue('A more precise written answer.');
    await page.route('**/api/commands', async route => { await f.apply('commander', { operation: 'comment', thread, body: 'A new constraint arrived after the choice was displayed.' }); await route.continue(); }, { times: 1 });
    await (await stood(pane.getByRole('button', { name: 'Installation only', exact: true }))).click();
    await expect(page.getByText('Response recorded · this question is closed.')).toBeVisible();
    expect((await f.state()).questions[0].answer).toBeTruthy();
    expect((await f.state()).comments.at(-1)!.actor).toBe('commander');
  } finally { await f.close(); }
});

test('a large proposal posted after the board loads opens in both views', async ({ page }) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const thread = await f.say(page); await f.enroll();
    const basis = (await f.thread(thread)).basis;
    const finalLine = 'Distinctive proposal final line 9217';
    const markdown = 'Proposal content.\n\n' + '**bold** '.repeat(7250) + '\n\n' + finalLine;
    const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis, title: 'Late large proposal', markdown, critique: { required: 0, reason: 'Fixture', exception: null } });
    expect((await page.request.get(`${f.origin}/agent-company/api/proposals/${proposal.key}`)).status()).toBe(401);
    expect((await page.request.get(`${f.origin}/agent-company/api/proposals/missing`, { headers: { Authorization: `Bearer ${f.token}` } })).ok()).toBe(false);
    expect((await f.state()).wiki.proposals.find(p => p.title === 'Late large proposal')!.content.length).toBeGreaterThan(65536);
    await wake(page);
    await page.getByRole('button', { name: 'Knowledge', exact: true }).click();
    await page.route('**/api/proposals/*', route => route.fulfill({ status: 503 }), { times: 1 });
    await page.locator('.proposal > summary').filter({ hasText: 'Late large proposal' }).click();
    await expect(page.getByText('Could not load the proposal.', { exact: false })).toBeVisible();
    await page.getByRole('button', { name: 'Retry', exact: true }).click();
    await expect(page.locator('.proposal .markdown')).toContainText(finalLine);
    await page.getByText('Exact Markdown & provenance', { exact: true }).click();
    await expect(page.locator('.proposal pre')).toContainText(finalLine);
  } finally { await f.close(); }
});

test('knowledge mode shows live review changes, adopted evidence and uncovered input without publication forms', async ({ page }, info) => {
  test.setTimeout(60000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const thread = await f.say(page); await f.enroll();
    const basis = (await f.thread(thread)).basis;
    const markdown = [
      'The installer owns one canonical instruction. New contrary input requires review.',
      '\n```mermaid\nflowchart LR\nA[Install] --> B[Review] --> C[Approve] --> D[Publish] --> E[Download]\n```',
      '\n```mermaid\ninvalid diagram\n```',
      '\n```mermaid\nsequenceDiagram\nA->>B: Done\n```',
      '\n```text\nflowchart TD\nC --> D\n```',
    ].join('\n');
    const proposal = await f.apply('fixture-codex', { operation: 'propose', thread, basis, title: 'Reusable installation judgment', markdown, critique: { required: 2, reason: 'Exercise both independent perspectives', exception: null } });
    await wake(page);
    await page.getByRole('button', { name: 'Knowledge', exact: true }).click();
    await expect(page.getByText('Reusable installation judgment · Independent critique incomplete', { exact: true })).toBeVisible();
    await page.getByText('Reusable installation judgment · Independent critique incomplete', { exact: true }).click();
    await expect(page.locator('.proposal .markdown pre code')).toHaveCount(4);
    await expect(page.locator('.proposal .markdown code[class]')).toHaveCount(0);
    const record = (context: string, lens: string, blocked = false) => ({ operation: 'review', thread, proposal: proposal.key, review: { digest: proposal.result.digest, basis, context, lens, verdict: blocked ? 'block' : 'pass', complete: true, available: true, unread: 'Real provider and human acceptance excluded', evidence: [{ reference: 'fixture-reviewed-subject', observation: 'Read the exact content and complete prefix' }], findings: blocked ? [{ id: 'late-finding', description: 'A newly delivered blocker must remain visible.', evidence: [{ reference: 'fixture-blocker', observation: 'The open pane must update its review evidence.' }] }] : [] } });
    await f.apply('fixture-codex', record('independent-intent','intent'));
    await f.apply('fixture-codex', record('independent-state','state'));
    await wake(page);
    await expect(page.getByText('Reusable installation judgment · Ready for adoption', { exact: true })).toBeVisible();
    // The open proposal must still pick up a late blocker on the real poll.
    const blocked = await f.apply('fixture-codex', record('independent-recovery','recovery', true));
    await expect(page.getByText('Reusable installation judgment · Independent critique incomplete', { exact: true })).toBeVisible();
    await page.getByText('recovery · delivered block · complete · available', { exact: true }).click();
    await expect(page.getByText('A newly delivered blocker must remain visible.', { exact: false })).toBeVisible();
    await f.apply('fixture-codex', { operation: 'dispose', thread, review: blocked.key, dispositions: [{ finding: 'late-finding', decision: 'act_before_ship', reason: 'Retain the live observation', resolution: [{ reference: 'fixture-resolution', observation: 'Observed the new blocker in the open pane before adoption' }] }] });
    const published = await f.apply('fixture-codex', { operation: 'publish', thread, proposal: proposal.key, digest: proposal.result.digest });
    await wake(page);
    await expect(page.getByText('Current · verified', { exact: true })).toBeVisible();
    const article = page.getByRole('article', { name: 'Published conclusion' });
    await expect(article.getByRole('img')).toHaveCount(2);
    await expect(article.locator('pre').nth(1)).toContainText('Could not draw this diagram. Showing the source.\ninvalid diagram');
    await expect(article.locator('pre code[class]')).toHaveCount(1);
    await expect(article.locator('pre code').last()).toHaveText('flowchart TD\nC --> D');
    await expect(page.getByRole('button', { name: 'Publish conclusion', exact: true })).toHaveCount(0);
    const downloadPromise = page.waitForEvent('download');
    await page.getByRole('button', { name: 'Download Markdown ↗', exact: true }).click();
    const downloaded = await downloadPromise;
    expect(await readFile((await downloaded.path())!, 'utf8')).toContain('canonical instruction');
    await f.reply(page, 'A new installer contradicts the previous conclusion.');
    await expect(page.getByText('Outdated · input or evidence changed', { exact: true })).toBeVisible();
    const view = await f.state();
    expect(view.journal.tasks).toHaveLength(0);
    expect(view.wiki.publications[0].id).toBe(published.key);
    await page.setViewportSize({ width: 390, height: 1000 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    const figure = article.locator('pre').first();
    await figure.getByRole('button', { name: 'Zoom in' }).click();
    expect(await figure.evaluate(el => {
      el.scrollLeft = el.scrollWidth;
      return el.scrollLeft > 0 && el.querySelector('button')!.getBoundingClientRect().left >= el.getBoundingClientRect().left;
    })).toBe(true);
    await figure.getByRole('button', { name: 'Fit to width' }).click();
    expect(await figure.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await page.screenshot({ path: info.outputPath('knowledge-mobile.png'), fullPage: true });
    await page.getByRole('button', { name: 'Conversation', exact: true }).click();
    await expect(page.getByText('Not covered by the adopted knowledge', { exact: true })).toBeVisible();
  } finally { await f.close(); }
});

test('a shared question exposes every affected identity and context from the overview', async ({ page }) => {
  test.setTimeout(45000);
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const thread = await f.say(page); await f.enroll();
    await f.apply('commander', { operation: 'discuss', target: { kind: 'document', id: 'shared-rule', reference: `docs/${'long-reference-'.repeat(30)}.md`, version: 'fixture-v1', anchor: null }, body: 'One shared deployment rule', session: 'fixture-codex' });
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'One shared rule has a reserved choice affecting 100 responsibilities.', options: ['Keep the boundary','Revise the boundary'], respondent: 'commander', affects: Array.from({ length: 100 }, (_, i) => ({ kind: 'document', id: `synthetic-responsibility-${i}`, reference: `fixture/responsibility/${i}`, version: `fixture-v${i}`, anchor: `Retained context for responsibility ${i}.` })), supersedes: null });
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByText('One shared choice affects 100 related responsibilities.')).toBeVisible();
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await f.zoom(page);
    await expect(page.getByText('Shared choice · 100 affected · inspect ↗')).toBeVisible();
    await page.getByRole('button', { name: /^Open conversation: Make first use/ }).click();
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByText('Affected responsibilities · 100', { exact: true }).click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: /^Open synthetic-responsibility-\d+ board/ })).toHaveCount(100);
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByText('Observed version: fixture-v99', { exact: true })).toBeVisible();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByText('Retained context for responsibility 99.', { exact: true })).toBeVisible();
    await page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Open synthetic-responsibility-99 board ↗', exact: true }).click();
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await page.getByRole('button', { name: /^Open conversation: One shared deployment rule/ }).click();
    await page.getByText('Delivery', { exact: true }).click();
    await expect(page.getByText(/message waits for main/)).toBeVisible();
    await expect(page.getByLabel('Input delivery', { exact: true }).getByText('Not delivered: AC_OVERLORD is not set')).toBeVisible();
    await page.setViewportSize({ width: 390, height: 1000 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  } finally { await f.close(); }
});

for (const switchContext of [false, true]) test(`a message being sent leaves the input free for a newer draft${switchContext ? ' after leaving and reopening the same conversation' : ' in the current conversation'}`, async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); const thread = await f.say(page);
    let release!: () => void;
    const gate = new Promise<void>(resolve => release = resolve);
    let arrived!: () => void;
    const waiting = new Promise<void>(resolve => arrived = resolve);
    const posted: string[] = [];
    await page.route('**/api/commands', async route => {
      posted.push(route.request().postDataJSON().key);
      // A poll can replace the outgoing preview as soon as the command commits.
      // Hold the request across navigation and the receipt in the same-pane case.
      if (switchContext) { arrived(); await gate; await route.continue(); return; }
      const response = await route.fetch(); arrived(); await gate; await route.fulfill({ response });
    });
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('The submitted message.');
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const send = pane.getByRole('button', { name: 'Send', exact: true });
    if (!switchContext) {
      await page.evaluate(() => {
        const set = Storage.prototype.setItem;
        Storage.prototype.setItem = function (key, value) {
          if (!key.startsWith('ac.pending.actor.')) return set.call(this, key, value);
          Storage.prototype.setItem = set;
          throw new DOMException('Full', 'QuotaExceededError');
        };
      });
      await send.click();
      const written = pane.getByRole('group', { name: 'Written message' });
      await expect(written.getByRole('alert')).toBeVisible();
      await expect(written.getByRole('button', { name: 'Edit' })).toBeEnabled();
    }
    await send.click();
    await waiting;
    const leaving = page.getByRole('article', { name: 'Outgoing message' });
    await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toHaveValue('');
    if (switchContext) {
      await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
      await page.getByRole('button', { name: /^Open conversation: Make first use/ }).click();
      await expect(leaving).toContainText('The submitted message.');
      await expect(leaving.getByRole('button', { name: 'Edit', exact: true })).toHaveCount(0);
      await page.getByRole('textbox', { name: 'Message', exact: true }).fill('A third draft from the reopened conversation.');
    } else await page.getByRole('textbox', { name: 'Message', exact: true }).fill('Second unsent draft typed while waiting.');
    const expectedDraft = switchContext ? 'A third draft from the reopened conversation.' : 'Second unsent draft typed while waiting.';
    release();
    await expect(leaving).toHaveCount(0);
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByRole('button', { name: 'Send', exact: true })).toBeEnabled();
    await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toHaveValue(expectedDraft);
    await page.reload();
    await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toHaveValue(expectedDraft);
    const comments = (await f.state()).comments.filter(c => c.thread === thread);
    expect(comments.map(c => c.body)).toEqual(['Make first use work without my help.', 'The submitted message.']);
    expect(posted).toEqual([comments[1].id]);
  } finally { await f.close(); }
});

test('what needs the commander lists the result they are named to judge and not an unrelated technical assessment', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); await f.say(page); await f.enroll();
    for (const [consumer, title] of [['commander', 'Human review result'], ['fixture-claude', 'Technical review result']]) {
      const receipt = await f.apply('fixture-codex', { operation: 'open', title, body: `Deliver ${title}`, requirements: 'Inspect the actual result.', session: 'fixture-codex', consumer });
      const task = receipt.result.object;
      const take = await f.apply('fixture-codex', { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected });
      await f.apply('fixture-codex', { operation: 'report', task, expected: (await f.thread(task)).basis.task!.expected, sortie: take.result.key, summary: 'Ready for the named consumer.', evidence: [{ reference: 'browser fixture', observation: 'Delivered result awaiting assessment.' }] });
    }
    await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
    await page.goto(`${f.origin}/agent-company/`);
    const waiting = page.getByRole('region', { name: 'Decisions waiting for you', exact: true });
    await expect(waiting.getByRole('link')).toContainText('Human review result');
    await waiting.getByRole('link').click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true }).getByText('Deliver Human review result', { exact: true }).first()).toBeVisible();
  } finally { await f.close(); }
});

test('finished tasks retain their result when their conversation has no assigned receiver', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page); await f.say(page); await f.enroll();
    const cases: { task: string; phase: string }[] = [];
    for (const phase of ['accepted', 'cancelled', 'ready']) {
      const receipt = await f.apply('fixture-codex', { operation: 'open', title: phase, body: phase, requirements: 'Retain the actual task state.', session: null, consumer: 'commander' });
      const task = receipt.result.object;
      if (phase === 'accepted') {
        const take = await f.apply('fixture-codex', { operation: 'take', task, expected: (await f.thread(task)).basis.task!.expected });
        const report = await f.apply('fixture-codex', { operation: 'report', task, expected: (await f.thread(task)).basis.task!.expected, sortie: take.result.key, summary: 'Delivered result.', evidence: [{ reference: '/srv/.store/evidence/run log.json:12', observation: 'Inspect the terminal state after receiver removal.' }] });
        await f.apply('commander', { operation: 'assess', task, expected: (await f.thread(task)).basis.task!.expected, report: report.result.key, verdict: 'accept', summary: 'Result inspected.', evidence: [{ reference: 'browser fixture', observation: 'Counterexample: The original was replaced.\nRuled out by reading the original message.' }] });
      } else if (phase === 'cancelled') {
        await f.apply('commander', { operation: 'cancel', task, expected: (await f.thread(task)).basis.task!.expected, reason: 'This work is no longer needed.' });
      }
      cases.push({ task, phase });
    }
    await f.apply('commander', { operation: 'revoke_commission', commission: (await f.state()).commissions[0].id, reason: 'The standing receiver is no longer available.' });
    for (const { task, phase } of cases) {
      expect((await f.thread(task)).session).toBeNull();
      const status = phase === 'accepted' ? 'Complete' : phase === 'cancelled' ? 'Cancelled' : 'Needs an owner';
      await f.zoom(page, phase);
      if (phase === 'ready') {
        await expect(page.locator(`article[data-thread="${task}"] .status`)).toHaveText(status);
      } else {
        // Finished work folds by fact on the board.
        await expect(page.getByRole('button', { name: `✓ Done · ${phase}`, exact: true })).toBeVisible();
        expect((await f.thread(task)).done).toBe(true);
      }
      expect((await f.state()).journal.tasks.find(t => t.id === task)!.state.phase).toBe(phase);
      await page.getByRole('toolbar', { name: 'Views', exact: true }).getByRole('button', { name: 'Home', exact: true }).click();
    }
    await f.zoom(page, cases[0].phase);
    await page.route('**/api/state*', async route => { const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } }); await route.fulfill({ response, json: { ...await response.json(), files: 'https://overlord.test/f/fixture' } }); });
    await page.getByRole('button', { name: '✓ Done · accepted', exact: true }).click(); await page.getByText(/^Work · /).click();
    await expect(page.getByRole('link', { name: '/srv/.store/evidence/run log.json:12' })).toHaveAttribute('href', `https://overlord.test/f/fixture?file=%2Fsrv%2F.store%2Fevidence%2Frun%20log.json&line=12&from=${encodeURIComponent(page.url())}`);
  } finally { await f.closeRouted(page); }
});

test('registered provider identity is visible before its pane is observed', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const kind = `a${'b'.repeat(63)}`;
    const label = `Member${'x'.repeat(90)}`;
    await f.apply('commander', { operation: 'register', session: 'future-member', engine: kind, provider_session: 'native-future-1', label });
    await f.connect(page);
    await page.getByRole('button', { name: 'Settings' }).click();
    const panel = page.getByRole('dialog', { name: 'Settings' });
    await panel.getByText('People & responsibility').click();
    await panel.getByText('Registered sessions').click();
    const row = panel.getByText(`${label} · ${kind}`);
    await expect(row).toBeVisible();
    expect(await row.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await expect(panel.getByText('native-future-1')).toBeVisible();
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(row).toBeVisible();
    expect(await row.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    expect(await panel.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await expect(panel.getByText('native-future-1')).toBeVisible();
  } finally { await f.close(); }
});

test('an unchanged workspace answers a poll without its state, and the page keeps what it shows until a change arrives', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    const thread = await f.say(page, 'Kept across an unchanged poll.');
    const polled = (status: number) => page.waitForResponse(r => r.url().endsWith('/api/state') && r.status() === status);
    await polled(304);
    await expect(page.getByText('Kept across an unchanged poll.').first()).toBeVisible();
    await expect(page.getByText('Workspace unavailable')).toHaveCount(0);
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Arrived with a changed poll.' });
    await polled(200);
    await expect(page.getByText('Arrived with a changed poll.').first()).toBeVisible();
  } finally { await f.close(); }
});

test('the configured tailnet identity opens the workspace without an access key, and another identity is asked for one', async ({ browser }) => {
  test.skip(process.platform !== 'linux', 'Proxy owner evidence is available only on Linux.');
  const f = new Fixture(); f.commanderLogin = 'commander@fixture.test';
  try {
    await f.start();
    const known = await browser.newContext({ extraHTTPHeaders: { 'Tailscale-User-Login': 'commander@fixture.test', 'X-Forwarded-For': '100.64.0.1' } });
    const page = await known.newPage();
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await expect(page.getByLabel('Access key', { exact: true })).toHaveCount(0);
    await f.say(page, 'Signed in by tailnet identity.');
    await page.evaluate(key => sessionStorage.setItem(key, '0'.repeat(64)), workspaceAccessKey);
    await page.reload();
    await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toBeVisible();
    await expect(page.getByLabel('Access key', { exact: true })).toHaveCount(0);
    await known.close();
    const other = await browser.newContext({ extraHTTPHeaders: { 'Tailscale-User-Login': 'visitor@fixture.test', 'X-Forwarded-For': '100.64.0.1' } });
    const visitor = await other.newPage();
    await visitor.goto(`${f.origin}/agent-company/`);
    await expect(visitor.getByLabel('Access key', { exact: true })).toBeVisible();
    await expect(visitor.getByRole('button', { name: 'New post-it on Everything else', exact: true })).toHaveCount(0);
    await other.close();
  } finally { await f.close(); }
});

test('standing checks belong to the whiteboard of their area, flag it when something needs attention and turn unknown when their source goes quiet', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    await page.getByRole('region', { name: 'ac repository', exact: true }).getByRole('link', { name: 'ac', exact: true }).click();
    const plot = page.getByRole('region', { name: '중대 whiteboard', exact: true });
    await expect(plot).toContainText('0 goals · 0 checks');
    await f.apply('fixture-codex', { operation: 'observe', valid_seconds: 600, readings: [{ subject: 'deployment', level: 'attention', summary: 'waiting 70 minutes' }, { subject: 'main branch', level: 'ok', summary: '' }] });
    await expect(plot.getByRole('img', { name: 'Needs attention', exact: true })).toBeVisible();
    await expect(plot).toContainText('2 checks');
    await expect(plot).toContainText('deployment');
    await expect(page.getByRole('region', { name: 'Standing conditions' })).toHaveCount(0);
    await plot.getByRole('link', { name: '중대', exact: true }).click();
    const strip = page.getByRole('region', { name: 'Standing conditions' });
    await expect(strip.locator('[data-level="attention"]')).toContainText('waiting 70 minutes');
    await expect(strip.locator('[data-level="attention"] [data-duty="waiting"]')).toContainText('nobody notified · waiting · since');
    await expect(strip.locator('[data-level="ok"] [data-duty]')).toHaveCount(0);
    await f.apply('fixture-codex', { operation: 'observe', valid_seconds: 1, readings: [{ subject: 'main branch', level: 'ok', summary: '' }, { subject: 'runner', level: 'unknown', summary: '' }, { subject: 'queue', level: 'attention', summary: 'three pull requests wait' }] });
    await expect(strip.locator('[data-level="unknown"]')).toHaveCount(3);
    await expect(strip.locator('[data-level="attention"]')).toHaveCount(0);
    await expect(strip.locator('[data-level="unknown"]').first()).toContainText('No report since');
    await expect(strip.locator('[data-level="unknown"]').nth(1)).toContainText('last reported as needing attention');
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(strip.locator('[data-level="unknown"]').first()).toBeVisible();
    expect(await strip.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    expect((await f.state()).comments).toEqual([]);
  } finally { await f.close(); }
});

test('An open conversation opens the pane of its receiver inside the board, asks overlord nothing itself, and closes back to it', async ({ page }) => {
  const f = new Fixture();
  f.overlord = { base: 'http://127.0.0.1:9', page: 'https://overlord.test' };
  try {
    await f.start();
    const overlord: string[] = [];
    await page.context().route('https://overlord.test/**', route => { overlord.push(new URL(route.request().url()).pathname); return route.fulfill({ contentType: 'text/html', body: '<p>Fixture pane</p>' }); });
    await f.connect(page);
    const thread = await f.say(page);
    const pane = page.getByRole('complementary', { name: 'Selected conversation', exact: true });
    const address = `${f.origin}/agent-company/other/${thread}`;
    await expect(page).toHaveURL(address);
    await expect(pane.getByRole('link', { name: 'Open the terminal' })).toHaveCount(0);
    await page.route('**/api/state*', async route => { const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } }); await route.fulfill({ response, json: { ...await response.json(), overlord: 'https://overlord.test', panes: { other: { host: 'other', pane: '%3' }, [thread]: { host: 'fix/ture', pane: '%1 2' } } } }); });
    const from = encodeURIComponent(page.url());
    const link = pane.getByRole('link', { name: 'Open the terminal' });
    // The address stays a real link to Overlord's own page, for a new tab or when the frame cannot open.
    await expect(link).toHaveAttribute('href', `https://overlord.test/t/fix%2Fture/1%202?from=${from}`);
    await page.setViewportSize({ width: 390, height: 844 });
    await pane.locator('.owner').evaluate(el => { el.firstChild!.textContent = 'With main · A very long receiver name and checkout location (tmux pane) · '; });
    const reachable = await link.evaluate(el => { const r = el.getBoundingClientRect(); const x = r.left + r.width / 2; const y = r.top + r.height / 2; return x >= 0 && x <= innerWidth && y >= 0 && y <= innerHeight && document.elementFromPoint(x, y) === el; });
    expect(reachable, 'a long receiver cannot clip the terminal link').toBe(true);
    await expect(page.getByRole('button', { name: 'Terminals', exact: true })).toBeVisible();
    // Overlord's fonts may load; nothing else is asked of it before a terminal is opened.
    const asked = () => overlord.filter(path => !path.startsWith('/vendor/inconsolata'));
    expect(asked()).toEqual([]);
    await link.click();
    await expect(page).toHaveURL(address);
    await expect(page.locator('.terminal-panel iframe')).toHaveAttribute('src', 'https://overlord.test/embed/t/fix%2Fture/1%202');
    // The page's policy lets the configured Overlord page draw in the frame.
    await expect(page.frameLocator('.terminal-panel iframe').getByText('Fixture pane')).toBeVisible();
    expect(asked()).toEqual(['/embed/t/fix%2Fture/1%202']);
    await page.goBack();
    await expect(page.locator('.terminal-panel')).toBeHidden();
    await expect(pane.getByRole('link', { name: 'Open the terminal' })).toBeVisible();
    await expect(page).toHaveURL(address);
  } finally { await f.closeRouted(page); }
});

test('a board change at 1MB/s updates the screen without a reconnect banner or a board-sized refresh', async ({ page }) => {
  test.setTimeout(120000);
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'A slow-link conversation', session: null })).result.thread as string;
    await f.connect(page);
    await expect(page.getByRole('region', { name: 'Everything else whiteboard', exact: true })).toBeVisible();
    await f.zoom(page);
    // Grow the board to a little over 12 MB of comments, as the live board grew past its bound.
    const db = new DatabaseSync(join(f.store, 'journal.sqlite3'), { timeout: 10000 });
    const template = JSON.parse((db.prepare('SELECT source FROM workspace_comments ORDER BY sequence LIMIT 1').get() as { source: string }).source);
    const insert = db.prepare('INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report,report_commit) VALUES (?,?,?,?,?,?,?,NULL,NULL)');
    for (let n = 0; n < 190; n++) {
      const id = `slow-bulk-${n}`;
      const body = randomBytes(48 * 1024).toString('base64');
      const event = structuredClone(template);
      event.id = id; event.timestamp = '2026-12-19T11:00:00.000Z';
      event.content = [{ type: 'text', text: body }];
      event.record = { ...event.record, parent: thread, body, actor: 'commander', main: true };
      const encoded = JSON.stringify(event);
      insert.run(id, thread, 'commander', body, '2026-12-19T11:00:00.000Z', encoded, createHash('sha256').update(encoded).digest('hex'));
    }
    db.close();
    const fullStarted = Date.now();
    const fullResponse = await page.request.get(`${f.origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${f.token}`, 'AC-View': 'board', 'AC-Refresh': '0' } });
    const fullBody = await fullResponse.body();
    const fullMs = Date.now() - fullStarted;
    expect(fullMs).toBeGreaterThan(0);
    expect(fullResponse.ok()).toBe(true);
    expect(fullBody.length).toBeGreaterThan(10_000_000);
    const reads: { refresh: boolean; thread: string | undefined; bytes: number; ms: number; status: number }[] = [];
    await page.route('**/api/state', async route => {
      const response = await route.fetch();
      const body = await response.body();
      const startedAt = Date.now();
      reads.push({ refresh: route.request().headers()['ac-refresh'] === '1', thread: route.request().headers()['ac-thread'], bytes: body.length, ms: 0, status: response.status() });
      // 1 MB/s link: the delay follows the bytes the server returned.
      const ms = Math.round(body.length / (1024 * 1024) * 1000);
      if (ms > 0) await new Promise(resolve => setTimeout(resolve, ms));
      reads.at(-1)!.ms = Date.now() - startedAt;
      await route.fulfill({ response, body });
    });
    await f.apply('commander', { operation: 'comment', thread, body: 'A board change crosses the slow link' });
    await expect(page.locator('[data-thread] .summary').first()).toContainText('A board change crosses the slow link', { timeout: 20000 });
    await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
    await expect(page.locator('[data-notice="workspace-stale"]')).toHaveCount(0);
    const narrow = reads.filter(read => read.refresh);
    expect(narrow.length).toBeGreaterThan(0);
    const biggest = Math.max(...narrow.map(read => read.bytes));
    expect(biggest).toBeLessThan(250_000);
    expect(fullBody.length).toBeGreaterThan(biggest * 20);
    // Also open the grown conversation and let another change arrive while it is open.
    await page.locator('[data-thread] .note-content').first().click();
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toBeVisible();
    await f.apply('commander', { operation: 'comment', thread, body: 'A change inside the open conversation' });
    await expect(page.getByRole('complementary', { name: 'Selected conversation', exact: true })).toContainText('A change inside the open conversation', { timeout: 20000 });
    await expect(page.locator('[data-notice="workspace-disconnected"]')).toHaveCount(0);
    const opened = reads.filter(read => read.refresh && read.thread === thread);
    expect(opened.length).toBeGreaterThan(0);
    expect(Math.max(...opened.map(read => read.bytes))).toBeLessThan(300_000);
  } finally {
    await page.unrouteAll({ behavior: 'wait' }).catch(() => undefined);
    await f.close();
  }
});


test('merging a preview keeps the full message and report text already held', () => {
  const long = 'x'.repeat(700);
  const before = {
    comments: [{ id: 'c', sequence: 1, thread: 't', actor: 'commander', body: long, images: [{ id: 'i' }], acknowledged_by: ['main'] }],
    journal: { tasks: [{ id: 'task', mission: 'm', reports: [{ id: 'r', summary: long, evidence: [{ reference: 'r', observation: 'kept' }] }], revisions: [{ revision: 1, mission_revision: 1, title: 'old one' }, { revision: 2, mission_revision: 1, title: 'old two' }], assessments: [], sorties: [] }] },
  } as unknown as Workspace;
  const after = {
    screen: true,
    comment_cursors: { t: '4' },
    comments: [{ id: 'c', sequence: 1, thread: 't', actor: 'commander', body: 'x'.repeat(512) + '…', preview: true, images: [], acknowledged_by: [] }],
    journal: { tasks: [{ id: 'task', mission: 'm', reports: [{ id: 'r', summary: 'x'.repeat(500), summary_preview: true }], revisions: [{ revision: 2, mission_revision: 1, title: 'new two' }], assessments: [], sorties: [] }] },
  } as unknown as Workspace & { screen: true };
  const merged = mergeScreen(before, after);
  expect(merged.comments[0]!.body).toBe(long);
  expect(merged.comments[0]!.images).toEqual([{ id: 'i' }]);
  expect(merged.comments[0]!.acknowledged_by).toEqual([]);
  expect(merged.journal.tasks[0]!.reports[0]!.summary).toBe(long);
  expect(merged.journal.tasks[0]!.reports[0]!.evidence).toEqual([{ reference: 'r', observation: 'kept' }]);
  expect(merged.journal.tasks[0]!.revisions.map(row => row.revision)).toEqual([1, 2]);
  expect(merged.journal.tasks[0]!.revisions.at(-1)!.title).toBe('new two');
  expect(merged.comment_cursors).toEqual({ t: '4' });
});


test('a refresh without the page file keeps the decisions already read with it', () => {
  const board = (page: Record<string, unknown>) => ({ comments: [], wiki: { proposals: [], publications: [{ id: 'p', digest: 'd', ...page }] } } as unknown as Workspace & { screen: true });
  const read = board({ html: '<p>Kept.</p>', decisions: [{ question: 'q', question_body: 'Which?', answer_body: 'This.' }] });
  expect(mergeScreen(read, board({ decisions: [] })).wiki.publications[0]!.decisions).toHaveLength(1);
  expect(mergeScreen(read, board({ html: '<p>Kept.</p>', decisions: [] })).wiki.publications[0]!.decisions).toEqual([]);
});


test('screen headers take the last full comment cursor, not a preview row', () => {
  const data = {
    comments: [{ id: 'late', sequence: 99, thread: 't', body: 'preview' }],
    comment_cursors: { t: '4' },
    amendment_cursors: { t: '2' },
  } as unknown as Workspace;
  expect(screenHeaders(data, 't')).toMatchObject({ 'AC-After': '4', 'AC-After-Amendment': '2' });
  expect(screenHeaders({ comments: data.comments } as unknown as Workspace, 't')).not.toHaveProperty('AC-After');
});


test('merge keeps backfilled task revisions in chronological order', () => {
  const board = (revisions: Record<string, unknown>[]) => ({
    comments: [],
    journal: { tasks: [{ id: 'task', mission: 'm', revisions, reports: [], assessments: [], sorties: [] }], missions: [] },
  } as unknown as Workspace);
  const first = mergeScreen(board([{ revision: 1, title: 'one' }]), { ...board([{ revision: 3, title: 'three' }]), screen: true } as unknown as Workspace & { screen: true });
  expect(first.journal.tasks[0]!.revisions.map(row => row.revision)).toEqual([1, 3]);
  const full = mergeScreen(first, { ...board([{ revision: 1, title: 'one' }, { revision: 2, title: 'two' }, { revision: 3, title: 'three' }]), screen: true } as unknown as Workspace & { screen: true });
  expect(full.journal.tasks[0]!.revisions.map(row => row.revision)).toEqual([1, 2, 3]);
  expect(full.journal.tasks[0]!.revisions.at(-1)!.title).toBe('three');
});

test('merging comments keeps preview explicit across preview, full and changed versions', () => {
  const sheet = (comments: Record<string, unknown>[]) => ({ comments, comment_cursors: {}, journal: { tasks: [], missions: [] } } as unknown as Workspace);
  const screen = (comments: Record<string, unknown>[]) => ({ screen: true, comments, journal: { tasks: [], missions: [] } } as unknown as Workspace & { screen: true });
  const row = (body: string, digest: string, extra: Record<string, unknown> = {}) => ({ id: 'c', sequence: 1, thread: 't', actor: 'commander', body, source: { session: 'ac.workspace', event: 'c', snapshot: digest }, amended: undefined, ...extra });
  const preview = row('x'.repeat(512) + '…', 'one', { preview: true });
  const screened = mergeScreen(sheet([]), screen([preview]));
  expect(screened.comments[0]!.preview).toBe(true);
  expect(screened.comments[0]!.body.length).toBe(513);
  const still = mergeScreen(screened, screen([{ ...preview, body: 'x'.repeat(512) + '…' }]));
  expect(still.comments[0]!.preview).toBe(true);
  const full = mergeScreen(still, screen([row('x'.repeat(800), 'one')]));
  expect(full.comments[0]!.preview).toBeUndefined();
  expect(full.comments[0]!.body.length).toBe(800);
  const sameDigestPreview = mergeScreen(full, screen([row('x'.repeat(512) + '…', 'one', { preview: true })]));
  expect(sameDigestPreview.comments[0]!.preview).toBeUndefined();
  expect(sameDigestPreview.comments[0]!.body.length).toBe(800);
  const boundary = 'x'.repeat(512) + 'Z';
  const heldBoundary = mergeScreen(sheet([]), screen([row(boundary, 'one')]));
  const previewBoundary = mergeScreen(heldBoundary, screen([row('x'.repeat(512) + '…', 'one', { preview: true })]));
  expect(previewBoundary.comments[0]!.preview).toBeUndefined();
  expect(previewBoundary.comments[0]!.body).toBe(boundary);
  expect(previewBoundary.comments[0]!.body.at(-1)).toBe('Z');
  const changed = mergeScreen(full, screen([row('y'.repeat(512) + '…', 'two', { preview: true, amended: { id: 'a', at: 'now', digest: 'two', original: 'y'.repeat(512) + '…' } })]));
  expect(changed.comments[0]!.preview).toBe(true);
  expect(changed.comments[0]!.body).toBe('y'.repeat(512) + '…');
});

test('screen cursors merge monotonically and clear screen_pending', () => {
  const before = { screen_pending: true, comment_cursors: { t: '5' }, amendment_cursors: { t: '7' }, comments: [], journal: { tasks: [], missions: [] } } as unknown as Workspace;
  const after = { screen: true, screen_pending: false, comment_cursors: { t: '3' }, amendment_cursors: { t: '9' }, message_state: { thread: 't', readers: [], uncovered: [], recent: [] }, comments: [], journal: { tasks: [], missions: [] } } as unknown as Workspace & { screen: true };
  const merged = mergeScreen(before, after);
  expect(merged.comment_cursors).toEqual({ t: '5' });
  expect(merged.amendment_cursors).toEqual({ t: '9' });
  expect(merged.screen_pending).toBe(false);
});

test('screen previews keep held full question, proposal content and decisions', () => {
  const base = {
    comment_cursors: {}, journal: { tasks: [], missions: [] }, wiki: { proposals: [], publications: [], owed: [], decisions_made: [] },
    questions: [], threads: [], comments: [],
  } as unknown as Workspace;
  const longBody = 'q'.repeat(800);
  const longAnswer = 'a'.repeat(800);
  const before = {
    ...base,
    questions: [{ id: 'q', state: 'answered', body: longBody, grounds: longBody, body_html: '<p>full</p>', grounds_html: '<p>grounds</p>' }],
    wiki: {
      proposals: [{ id: 'p', digest: 'd', content: longBody, html: `<p>${longBody}</p>`, decisions: [{ thread: 't', question: 'q', question_body: longBody, answer: 'a', answer_body: longAnswer }] }],
      publications: [{ id: 'pub', digest: 'd', html: `<p>${longBody}</p>`, decisions: [{ thread: 't', question: 'q', question_body: longBody, answer: 'a', answer_body: longAnswer }], decisions_old: 1 }],
      owed: [], decisions_made: [],
    },
  } as unknown as Workspace;
  const after = {
    ...base,
    screen: true,
    questions: [{ id: 'q', state: 'answered', body: 'q'.repeat(512) + '…', body_preview: true, grounds: 'q'.repeat(512) + '…', grounds_preview: true }],
    wiki: {
      proposals: [{ id: 'p', digest: 'd', content: '', html: '', content_omitted: true, html_omitted: true, decisions: [{ thread: 't', question: 'q', question_body: 'q'.repeat(512) + '…', question_body_preview: true, answer: 'a', answer_body: 'a'.repeat(512) + '…', answer_body_preview: true }] }],
      publications: [{ id: 'pub', digest: 'd', html: `<p>${longBody}</p>`, decisions: [{ thread: 't', question: 'q', question_body: 'q'.repeat(512) + '…', question_body_preview: true, answer: 'a', answer_body: 'a'.repeat(512) + '…', answer_body_preview: true }] }],
      owed: [], decisions_made: [],
    },
  } as unknown as Workspace & { screen: true };
  const merged = mergeScreen(before, after);
  expect(merged.questions[0]!.body).toBe(longBody);
  expect(merged.questions[0]!.grounds).toBe(longBody);
  expect(merged.questions[0]!.body_html).toBe('<p>full</p>');
  expect(merged.questions[0]!.grounds_html).toBe('<p>grounds</p>');
  expect((merged.questions[0] as unknown as Record<string, unknown>).body_preview).toBeUndefined();
  expect(merged.wiki.proposals[0]!.content).toBe(longBody);
  expect(merged.wiki.proposals[0]!.html).toBe(`<p>${longBody}</p>`);
  expect(merged.wiki.proposals[0]!.decisions[0]!.answer_body).toBe(longAnswer);
  expect(merged.wiki.publications[0]!.decisions![0]!.answer_body).toBe(longAnswer);
});


test('screen discards a held proposal body when an omitted version changes digest', () => {
  const base = { comment_cursors: {}, journal: { tasks: [], missions: [] }, wiki: { proposals: [], publications: [], owed: [], decisions_made: [] }, questions: [], threads: [], comments: [] } as unknown as Workspace;
  const before = { ...base, wiki: { ...base.wiki, proposals: [{ id: 'p', digest: 'old', content: 'old content', html: '<p>old content</p>' }] } } as unknown as Workspace;
  const after = { ...base, screen: true, wiki: { ...base.wiki, proposals: [{ id: 'p', digest: 'new', content_omitted: true, html_omitted: true }] } } as unknown as Workspace & { screen: true };
  const proposal = mergeScreen(before, after).wiki.proposals[0]!;
  expect(proposal.content).toBeUndefined();
  expect(proposal.html).toBeUndefined();
});

test('a whole text that replaces a shortened one drops its mark', () => {
  const board = (question: object, decision: object) => ({ screen: true, comments: [], journal: { tasks: [], missions: [] }, questions: [{ id: 'q', ...question }], wiki: { proposals: [], publications: [], owed: [], decisions_made: [{ question: 'q', ...decision }] } }) as unknown as Workspace & { screen: true };
  const whole = `${'g'.repeat(700)}…`, short = `${'g'.repeat(512)}…`;
  const merged = mergeScreen(board({ body: short, body_preview: true, grounds: short, grounds_preview: true }, { answer_body: short, answer_body_preview: true }), board({ body: whole, grounds: whole }, { answer_body: whole }));
  expect(merged.questions[0]).toEqual({ id: 'q', body: whole, grounds: whole });
  expect(merged.wiki.decisions_made[0]).toEqual({ question: 'q', answer_body: whole });
});

test('reviews held for a proposal are not whole once its reviews changed', () => {
  const board = (proposal: object) => ({ screen: true, comments: [], journal: { tasks: [], missions: [] }, questions: [], wiki: { proposals: [{ id: 'p', digest: 'd', ...proposal }], publications: [], owed: [], decisions_made: [] } }) as unknown as Workspace & { screen: true };
  const held = board({ reviews_digest: 'one', reviews: [] }), reviews = (digest: object) => mergeScreen(held, board(digest)).wiki.proposals[0]!.reviews;
  expect(reviews({ reviews_digest: 'one' })).toEqual([]);
  expect(reviews({ reviews_digest: 'two' })).toBeUndefined();
  expect(reviews({}), 'a server that sends no digest').toEqual([]);
});

test('a conversation whose corrections are still arriving is not all here, though its coverage did not change', () => {
  const answer = (screen_pending: boolean) => ({ screen_pending, threads: [{ id: 't', coverage: { digest: 'd' } }], comments: [], wiki: { proposals: [], publications: [] } }) as unknown as Workspace;
  const after = (pending: boolean) => { const data = answer(pending); return covers({ ...data, lacking: lacking(heldBy({ t: 'd' }, data, true, 't'), data) }, 't'); };
  expect(after(true)).toBe(false);
  expect(after(false)).toBe(true);
});
