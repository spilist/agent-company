import { test, expect, type Locator, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { workspaceAccessKey } from '../src/workspace.ts';
import { Fixture } from './workspace-fixture.ts';
import { kept, longBoard, message, onScreen, open, pane, send, shot, sizes, started, toAnswer, toMessage, turned, stood } from './comment-fixture.ts';

const png = { name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') };
const box = async (target: Locator) => (await target.boundingBox())!;

for (const [name, width, height, touch] of [sizes[0], sizes[2]]) test.describe(name, () => {
  test.use({ viewport: { width, height }, hasTouch: touch });

  test('a board opens ready to write and a conversation opens with its input at the bottom', async ({ page }, info) => {
    const f = await started(page);
    try {
      const board = page.getByRole('region', { name: 'Everything else whiteboard', exact: true });
      const fresh = await f.fresh(page);
      expect(await board.evaluate((b, form) => b.contains(form), await fresh.elementHandle())).toBe(true);
      const note = fresh.getByRole('textbox', { name: 'New post-it', exact: true });
      await expect(note).toBeVisible();
      if (touch) { await note.tap(); await expect(page.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible(); await fresh.getByRole('button', { name: 'Hide keyboard' }).tap(); }
      expect((await box(note)).width, 'the input has the width of its board').toBeGreaterThanOrEqual((await box(board)).width - 40);
      await note.fill('Held on the board');
      await fresh.getByRole('button', { name: 'Write', exact: true }).click();
      await expect(fresh.getByRole('group', { name: 'Written message', exact: true })).toBeVisible();
      await expect(fresh, 'a board that holds something written keeps its input').toBeVisible();

      await open(page, 'Alpha plan');
      const form = pane(page).getByRole('form', { name: 'Message composer', exact: true });
      await expect(message(page)).toBeVisible();
      await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toHaveCount(1);
      // A keyboard device is ready to type; a touch screen keeps its keyboard down until the input is touched.
      await expect(touch ? pane(page).getByRole('heading', { level: 2 }) : message(page)).toBeFocused();
      if (touch) { await message(page).tap(); await expect(page.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible(); await form.getByRole('button', { name: 'Hide keyboard' }).tap(); }
      await expect.poll(async () => {
        const p = await box(pane(page)); const c = await box(form); const b = await box(pane(page).locator('.pane-body'));
        return Math.abs(p.y + p.height - (c.y + c.height)) <= 1 && b.y + b.height <= c.y + 1 && p.y + p.height <= height && c.width <= p.width;
      }).toBe(true);
      expect((await box(message(page))).width, 'the input has the width of the conversation').toBeGreaterThan((await box(pane(page))).width - 30);
      for (const view of ['Knowledge', 'Conversation']) { await pane(page).getByRole('button', { name: view, exact: true }).click(); await expect(form).toBeVisible(); }
      await page.screenshot({ path: info.outputPath(`conversation-${name}.png`) });
    } finally { await f.close(); }
  });


});

test.describe('short touch viewport', () => {
  const [name, width, height, touch] = sizes[0];
  test.use({ viewport: { width, height }, hasTouch: touch });

  test('a long written message and a raised keyboard leave the input and send in view, and a sent message is scrolled into view', async ({ page }, info) => {
    test.setTimeout(60000);
    const f = await started(page, ['Alpha plan']);
    try {
      const thread = (await f.state()).comments[0].thread;
      for (let i = 1; i <= 14; i++) await f.apply('fixture-codex', { operation: 'comment', thread, body: `Reply ${i}\n${'A line of an earlier reply. '.repeat(6)}` });
      await open(page, 'Alpha plan');
      const body = pane(page).locator('.pane-body'); const last = pane(page).getByRole('article').last();
      const landed = async () => { const b = await box(body); const m = await box(last); return m.y + m.height <= b.y + b.height + 1 && m.y + m.height > b.y; };
      await expect(last).toContainText('Reply 14');
      await expect.poll(landed, 'the conversation opens at its latest message').toBe(true);
      const long = Array.from({ length: 60 }, (_, i) => `Line ${i + 1} of a long written message.`).join('\n');
      await message(page).fill(long);
      await pane(page).getByRole('button', { name: 'Write', exact: true }).click();
      await expect(kept(page)).toHaveCount(1);
      const usable = async () => await onScreen(page, message(page)) && await onScreen(page, send(page)) && (await box(body)).height >= 30;
      await expect.poll(usable).toBe(true);
      expect((await box(pane(page).locator('form.composer .above'))).height, 'what is written scrolls within a bounded block').toBeLessThanOrEqual(height * 0.4 + 1);
      await shot(page, info, `${name}-long-written-input-visible`);
      await message(page).fill(long);
      await expect.poll(usable, 'also while a long text is typed').toBe(true);
      await message(page).fill('');

      // A keyboard that resizes the page (interactive-widget=resizes-content): the viewport loses 300px.
      await page.setViewportSize({ width, height: height - 300 });
      await expect.poll(usable).toBe(true);
      expect((await box(send(page))).y + (await box(send(page))).height).toBeLessThanOrEqual(height - 300);
      await shot(page, info, `${name}-keyboard-up`);
      await page.setViewportSize({ width, height });

      await send(page).click();
      await expect(kept(page)).toHaveCount(0);
      await expect(last).toContainText('Line 60 of a long written message.');
      await expect.poll(landed, 'the sent message is where the eye is').toBe(true);
      await shot(page, info, `${name}-after-send-scrolled`);
    } finally { await f.close(); }
  });

  test('attached images show as thumbnails, a deletion can be undone, and on a touch screen every control is at least 44px', async ({ page }, info) => {
    const f = await started(page);
    try {
      const original = (await f.state()).comments.find(c => c.body === 'Alpha plan')!;
      await f.apply('commander', { operation: 'amend', thread: original.thread, comment: original.id, body: 'Alpha plan, amended' });
      await page.reload();
      await open(page, 'Alpha plan, amended');
      const sized: [string, Locator][] = [['Close', page.getByRole('button', { name: 'Close conversation', exact: true })]];
      const button = (label: string) => pane(page).getByRole('button', { name: label, exact: true });
      await pane(page).getByLabel('Attach images', { exact: true }).setInputFiles(png);
      const attached = pane(page).locator('.thumb img');
      await expect(attached).toBeVisible();
      expect(await attached.evaluate((img: HTMLImageElement) => img.naturalWidth > 0 && img.getBoundingClientRect().width <= 64)).toBe(true);
      sized.push(['Remove attached image', button('Remove attached image')], ['Attach an image', button('Attach an image')], ['Write', button('Write')], ['Send', send(page)]);
      for (const [label, control] of sized.splice(0)) { const b = await box(control); if (touch) expect(Math.min(b.width, b.height), label).toBeGreaterThanOrEqual(44); }
      await message(page).fill('With a picture');
      await button('Write').click();
      await expect(kept(page).locator('img'), 'the written message shows its picture').toBeVisible();
      expect((await f.state()).drafts![0].command.images).toHaveLength(1);
      await shot(page, info, `${name}-thumbnails`);

      const own = pane(page).getByRole('article', { name: 'Message from You', exact: true });
      sized.push(['Edit written', kept(page).getByRole('button', { name: 'Edit', exact: true })], ['Delete', kept(page).getByRole('button', { name: 'Delete', exact: true })], ['Edit sent', own.getByRole('button', { name: 'Edit', exact: true })], ['Original', own.locator('.original summary')]);
      for (const [label, control] of sized.splice(0)) { const b = await box(control); if (touch) expect(Math.min(b.width, b.height), label).toBeGreaterThanOrEqual(44); }
      await kept(page).getByRole('button', { name: 'Edit', exact: true }).click();
      await own.getByRole('button', { name: 'Edit', exact: true }).click();
      sized.push(['Save', button('Save')], ['Cancel', kept(page).getByRole('button', { name: 'Cancel', exact: true })], ['Save edit', button('Save edit')]);
      for (const [label, control] of sized.splice(0)) { const b = await box(control); if (touch) expect(Math.min(b.width, b.height), label).toBeGreaterThanOrEqual(44); }
      await kept(page).getByRole('button', { name: 'Cancel', exact: true }).click();
      await kept(page).getByRole('button', { name: 'Delete', exact: true }).click();
      await expect(kept(page)).toHaveCount(0);
      expect((await f.state()).drafts).toEqual([]);
      const undo = button('Undo delete'); const u = await box(undo);
      if (touch) expect(Math.min(u.width, u.height), 'Undo delete').toBeGreaterThanOrEqual(44);
      await undo.click();
      await expect(kept(page)).toContainText('With a picture');
      await expect(kept(page).locator('img')).toBeVisible();
      expect((await f.state()).drafts!.map(d => [d.command.body, d.command.images?.length])).toEqual([['With a picture', 1]]);
    } finally { await f.close(); }
  });
});

test('a keyboard that overlays the page ends the conversation pane where the visible page ends', async ({ page }) => {
  // Chromium has no overlaying keyboard to raise here, so the visual viewport the page reads is replaced by one the test moves.
  await page.addInitScript(() => { const view = Object.assign(new EventTarget(), { height: innerHeight, offsetTop: 0 }); Object.defineProperty(window, 'visualViewport', { value: view }); });
  await page.setViewportSize({ width: 390, height: 664 });
  const f = await started(page);
  try {
    await open(page, 'Alpha plan');
    const edges = async () => { const p = await box(pane(page)); const s = await box(send(page)); const m = await box(message(page)); return { top: p.y, bottom: p.y + p.height, send: s.y + s.height, input: m.y }; };
    expect((await edges()).bottom).toBe(664);
    const move = (height: number, offsetTop: number) => page.evaluate(([h, o]) => { Object.assign(window.visualViewport!, { height: h, offsetTop: o }); window.visualViewport!.dispatchEvent(new Event('resize')); }, [height, offsetTop]);
    await move(364, 0);
    await expect.poll(async () => (await edges()).bottom).toBe(364);
    expect((await edges()).send).toBeLessThanOrEqual(364);
    await move(364, 120);
    await expect.poll(edges).toMatchObject({ top: 120, bottom: 484 });
    const now = await edges();
    expect(now.input).toBeGreaterThan(120); expect(now.send).toBeLessThanOrEqual(484);
    await move(664, 0);
    await expect.poll(async () => (await edges()).bottom).toBe(664);
  } finally { await f.close(); }
});

// The commander writes in three places: the top of the board, inside a conversation, and in answer to a decision.
// They are one frame at one spot; only where the words go and what each control sends differs.
test('the three places to write are built from one frame', () => {
  const read = (file: string) => readFileSync(new URL(`../src/${file}`, import.meta.url), 'utf8');
  const source = read('Composer.svelte');
  expect(source, 'the input draws through the shared frame').toContain("import ComposerFrame from './ComposerFrame.svelte'");
  expect(source, 'the input has no form of its own').not.toContain('<form');
  expect(read('QuestionCard.svelte'), 'the card holds no input of its own').not.toMatch(/<form|<textarea|<AnswerInput/);
});

for (const [width, height, touch] of [[390, 844, true], [1280, 800, false]] as const) {
  test(`one input at the bottom writes to the conversation or to the decision the person turns it to, at ${width}px`, async ({ browser }) => {
    const f = new Fixture();
    const context = await browser.newContext({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
    const page = await context.newPage();
    const rect = async (form: ReturnType<Page['getByRole']>) => form.evaluate(el => { const r = el.getBoundingClientRect(); return { left: r.left, right: r.right, bottom: r.bottom, width: r.width }; });
    try {
      await f.start();
      await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Alpha plan', session: 'fixture-codex' });
      const thread = (await f.state()).comments[0].thread;
      await f.enroll();
      await f.openAuthenticated(page, '/agent-company/other');
      await open(page, 'Alpha plan');
      const writing = pane(page).getByRole('form', { name: 'Message composer', exact: true });
      const answering = pane(page).getByRole('form', { name: 'Decision answer composer', exact: true });
      await expect(writing).toBeVisible();
      await expect(answering).toHaveCount(0);
      await message(page).fill('Words not yet sent');
      await message(page).blur();
      const where = await rect(writing);
      expect(where.bottom, 'the conversation input is inside the screen').toBeLessThanOrEqual(height);

      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Review the whole page?', options: ['Review now', 'Later'], respondent: 'commander', affects: [], supersedes: null });
      await expect(pane(page).getByRole('button', { name: 'Later', exact: true })).toBeAttached();
      await expect(message(page), 'a decision that arrives leaves the input as it was').toHaveValue('Words not yet sent');
      const element = await message(page).elementHandle();
      await toAnswer(page);
      // The same input in the very place, now empty for the answer; the message keeps its words apart.
      await expect(writing).toHaveCount(0);
      await expect(pane(page).locator('form.composer')).toHaveCount(1);
      expect(await answering.getByLabel('Your answer', { exact: true }).evaluate((input, before) => input === before, element)).toBe(true);
      const there = await rect(answering);
      expect(there.bottom).toBeCloseTo(where.bottom, 0);
      expect(there.left).toBeCloseTo(where.left, 0);
      expect(there.width).toBeCloseTo(where.width, 0);
      // The same controls, one for each action the decision takes: attach, note, comment, answer.
      for (const control of ['Attach an image to the answer', 'Note only', 'Comment', 'Send answer ↗']) await expect(answering.getByRole('button', { name: control, exact: true })).toBeVisible();
      for (const control of ['Note only', 'Comment', 'Send answer ↗']) await expect(answering.getByRole('button', { name: control, exact: true })).toBeDisabled();

      // A note keeps the decision open and goes to the conversation as a comment; the answer closes it.
      const opinion = answering.getByLabel('Your answer', { exact: true });
      await opinion.fill('Keep it small.');
      await answering.getByRole('button', { name: 'Note only', exact: true }).click();
      await expect(opinion).toHaveValue('');
      await expect.poll(async () => (await f.state()).comments.some(c => c.thread === thread && c.body === 'Keep it small.')).toBe(true);
      expect((await f.state()).questions.find(q => q.thread === thread)?.state).toBe('yours');
      await expect(answering).toBeVisible();

      await opinion.fill('Not today.');
      await (await stood(pane(page).getByRole('button', { name: 'Later', exact: true }))).click();
      await expect.poll(async () => (await f.state()).questions.find(q => q.thread === thread)?.state).toBe('answered');
      await expect(answering).toHaveCount(0);
      await expect(message(page)).toHaveValue('Words not yet sent');
      expect(await rect(writing)).toEqual(where);
    } finally { await context.close(); await f.close(); }
  });
}

for (const [width, height, touch] of [[390, 844, true], [1280, 800, false]] as const) {
  test(`the top-level request shares the bottom-fixed frame with Message and the decision answer at ${width}px`, async ({ browser }) => {
    test.setTimeout(90000);
    const f = new Fixture();
    const context = await browser.newContext({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
    const page = await context.newPage();
    const shape = (form: Locator) => form.evaluate(el => {
      const text = el.querySelector('textarea')!, row = el.querySelector('.row')!;
      const r = el.getBoundingClientRect(), t = text.getBoundingClientRect(), w = row.getBoundingClientRect(), cs = getComputedStyle(el);
      const inset = (box: DOMRect) => [Math.round(box.left - r.left), Math.round(r.right - box.right)];
      return {
        display: cs.display, columns: cs.gridTemplateColumns.split(' ').filter(Boolean).length,
        padding: [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft].map(parseFloat), gap: [cs.rowGap, cs.columnGap].map(parseFloat),
        stacked: w.top >= t.bottom - 1, textFill: inset(t), rowFill: inset(w),
      };
    });
    const bottom = (form: Locator, container: Locator) => Promise.all([form.boundingBox(), container.boundingBox()]).then(([a, b]) => Math.abs((a!.y + a!.height) - (b!.y + b!.height)));
    const ask = async (thread: string, body: string, options: string[]) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options, respondent: 'commander', affects: [], supersedes: null })).key as string;
    try {
      await f.start();
      const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Alpha plan', session: 'fixture-codex' })).result.thread as string;
      await f.enroll();
      for (let n = 1; n <= 8; n++) {
        const own = (await f.apply('fixture-codex', { operation: 'discuss', target: { kind: 'main' }, body: `Board thread ${n}`, session: 'fixture-codex' })).result.thread as string;
        await ask(own, `Decision ${n}: keep this board long enough to scroll at this size.`, ['Keep', 'Drop']);
      }
      const decision = await ask(thread, 'Review the whole page?', ['Review now', 'Later']);
      await f.openAuthenticated(page, '/agent-company/');
      await f.whole(page);
      const request = page.getByRole('form', { name: 'New request composer', exact: true });
      const stage = page.locator('.stage');
      await expect(request).toBeVisible();
      const requestShape = await shape(request);
      expect(requestShape.stacked, 'the top-level request puts its controls below the input').toBe(true);
      expect(await bottom(request, stage), 'the top-level request ends at the bottom of the visible board').toBeLessThanOrEqual(1);
      const before = (await request.boundingBox())!;
      await stage.evaluate(el => { el.scrollTop = el.scrollHeight; });
      await expect.poll(() => stage.evaluate(el => el.scrollTop), 'the long board scrolls').toBeGreaterThan(0);
      const after = (await request.boundingBox())!;
      expect(Math.abs(after.y - before.y), 'the top-level request stays at the bottom while the board scrolls').toBeLessThanOrEqual(0.5);
      expect(Math.abs(after.x - before.x)).toBeLessThanOrEqual(0.5);
      expect(Math.abs(after.width - before.width)).toBeLessThanOrEqual(0.5);

      if (!touch) {
        // A laptop can receive touch events while its primary pointer remains fine.
        expect(await page.evaluate(() => matchMedia('(pointer: fine)').matches)).toBe(true);
        const input = request.getByRole('textbox');
        await input.dispatchEvent('pointerdown', { pointerType: 'touch' });
        await input.dispatchEvent('click');
        await expect(request.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible();
        expect(await bottom(request, stage), 'touch keeps the request docked on a fine-pointer laptop').toBeLessThanOrEqual(1);
        expect(await onScreen(page, input)).toBe(true);
        expect(await onScreen(page, request.locator('.send'))).toBe(true);
        await request.getByRole('button', { name: 'Hide keyboard' }).click();
        expect(await bottom(request, stage)).toBeLessThanOrEqual(1);
      }

      await page.locator(`[data-decision="${decision}"]`).getByRole('link', { name: 'Open decision', exact: true }).click();
      const answering = pane(page).getByRole('form', { name: 'Decision answer composer', exact: true });
      await expect(answering).toBeVisible();
      if (width >= 1200) {
        const paneLeft = (await pane(page).boundingBox())!.x, boardRight = (await request.boundingBox())!.x + (await request.boundingBox())!.width;
        expect(boardRight, 'the pinned board request stays inside the board column beside the pane').toBeLessThanOrEqual(paneLeft + 1);
      }
      expect(await shape(answering), 'the decision answer has the same frame shape as the top-level request').toEqual(requestShape);
      await (await stood(pane(page).getByRole('button', { name: 'Later', exact: true }))).click();
      const writing = pane(page).getByRole('form', { name: 'Message composer', exact: true });
      await expect(writing).toBeVisible();
      expect(await shape(writing), 'Message has the same frame shape as the top-level request').toEqual(requestShape);
      expect(await bottom(writing, pane(page)), 'Message ends at the bottom of its pane').toBeLessThanOrEqual(1);
      expect((await writing.boundingBox())!.y + (await writing.boundingBox())!.height).toBeLessThanOrEqual(height);
    } finally { await context.close(); await f.close(); }
  });
}

for (const [width, height, touch] of [[390, 844, true], [1280, 800, false]] as const) test.describe(`beside an open decision at ${width}px`, () => {
  test.use({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
  const asked = async (page: Page) => {
    const f = await started(page, ['Alpha plan']);
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    const ask = async () => f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Review the whole page?', options: ['Review now', 'Later'], respondent: 'commander', affects: [], supersedes: null });
    const state = async () => (await f.state()).questions.find(q => q.thread === thread)?.state;
    return { f, thread, ask, state, answering: pane(page).getByRole('form', { name: 'Decision answer composer', exact: true }) };
  };

  test('an image goes to main as an ordinary comment and the decision stays open', async ({ page }, info) => {
    const { f, thread, ask, state, answering } = await asked(page);
    try {
      await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      const sent: Record<string, unknown>[] = [];
      page.on('request', request => { if (request.url().endsWith('/api/commands')) sent.push(request.postDataJSON().command); });
      await answering.getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await expect(answering.locator('.thumb img')).toBeVisible();
      await shot(page, info, `w${width}-decision-image`);
      const comment = answering.getByRole('button', { name: 'Comment', exact: true });
      expect(await onScreen(page, comment)).toBe(true);
      await comment.click();
      await expect.poll(async () => (await f.state()).comments.filter(c => c.thread === thread && c.images.length === 1).length).toBe(1);
      expect(sent).toHaveLength(1);
      expect(sent[0]).toMatchObject({ operation: 'comment', thread });
      expect(sent[0], 'main reads it like any message').not.toHaveProperty('opinion_only');
      expect(await state()).toBe('yours');
      await expect(answering).toBeVisible();
      await expect(answering.locator('.thumb')).toHaveCount(0);
    } finally { await f.close(); }
  });

  test('a decision opened by its address is what the reader shows, though its input is taller than Message', async ({ page }) => {
    const { f, thread, ask, answering } = await asked(page);
    try {
      await open(page, 'Alpha plan');
      await expect(message(page)).toBeVisible();
      const address = page.url();
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Earlier.\n'.repeat(120) });
      const { key } = await ask();
      await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Later.\n'.repeat(120) });
      await page.goto(`${address}?decision=${key}`);
      await expect(answering).toBeVisible();
      const offset = () => pane(page).locator(`article[data-decision-target="${key}"]`).evaluate(el => Math.abs(el.getBoundingClientRect().top - el.closest('.pane-body')!.getBoundingClientRect().top));
      await expect.poll(offset).toBeLessThan(20);
      // Hold past the resize that the taller input causes.
      await page.evaluate(() => new Promise<void>(done => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
      expect(await offset()).toBeLessThan(20);
    } finally { await f.close(); }
  });

  test('a draft and a written message stay in reach, and the answer waits in turn', async ({ page }, info) => {
    const { f, thread, ask, state, answering } = await asked(page);
    try {
      await open(page, 'Alpha plan');
      const writing = pane(page).getByRole('form', { name: 'Message composer', exact: true });
      await message(page).fill('Written before the question');
      await writing.getByRole('button', { name: 'Write', exact: true }).click();
      await expect(kept(page)).toHaveCount(1);
      await message(page).fill('Half a thought');
      await message(page).blur();
      await ask();
      await toAnswer(page);
      await expect(writing).toHaveCount(0);
      await answering.getByLabel('Your answer', { exact: true }).fill('Probably later');
      await shot(page, info, `w${width}-unsent-message-waits`);

      await answering.getByRole('button', { name: 'Message · not sent yet', exact: true }).click();
      await expect(answering).toHaveCount(0);
      await expect(message(page)).toHaveValue('Half a thought');
      await shot(page, info, `w${width}-message-beside-decision`);
      const back = writing.getByRole('button', { name: 'Answer the decision · not sent yet', exact: true });
      for (const control of [message(page), send(page), back, kept(page).getByRole('button', { name: 'Edit', exact: true }), kept(page).getByRole('button', { name: 'Delete', exact: true })]) {
        expect(await onScreen(page, control)).toBe(true);
        await control.click({ trial: true });
      }
      // Writing without sending, then sending everything written, as without a decision.
      await writing.getByRole('button', { name: 'Write', exact: true }).click();
      await expect(kept(page)).toHaveCount(2);
      await send(page).click();
      await expect.poll(async () => (await f.state()).comments.filter(c => c.thread === thread).map(c => c.body)).toEqual(expect.arrayContaining(['Written before the question', 'Half a thought']));
      expect(await state()).toBe('yours');

      await back.click();
      await expect(answering.getByLabel('Your answer', { exact: true })).toHaveValue('Probably later');
      await expect(writing).toHaveCount(0);
      await expect(answering.getByRole('button', { name: 'Write a message', exact: true })).toBeVisible();
    } finally { await f.close(); }
  });
});

test('opening a conversation with a decision is ready to type on a keyboard device', async ({ page }) => {
  const f = await started(page, ['Alpha plan']);
  try {
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Review the whole page?', options: ['Review now', 'Later'], respondent: 'commander', affects: [], supersedes: null });
    await open(page, 'Alpha plan');
    await toAnswer(page);
    const answer = pane(page).getByLabel('Your answer', { exact: true });
    await expect(answer).toBeFocused();
    // The send keys reach main from here too, with whatever is written.
    await page.keyboard.type('From the keyboard');
    await page.keyboard.press('Control+Shift+Enter');
    await expect.poll(async () => (await f.state()).comments.filter(c => c.thread === thread).map(c => c.body)).toContain('From the keyboard');
    expect((await f.state()).questions.find(q => q.thread === thread)?.state).toBe('yours');
  } finally { await f.close(); }
});

test('words being typed go on in their own input when a decision arrives or is replaced', async ({ page }) => {
  const f = await started(page, ['Alpha plan']);
  try {
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    const ask = async (body: string, options: string[]) => f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options, respondent: 'commander', affects: [], supersedes: null });
    const choice = (name: string) => pane(page).getByRole('button', { name, exact: true });
    await open(page, 'Alpha plan');
    await message(page).click();
    await page.keyboard.type('Mid-sentence');
    await ask('First?', ['One']);
    await expect(choice('One')).toBeVisible();
    await page.keyboard.type(' goes on');
    await ask('Second?', ['Two']);
    await expect(choice('Two')).toBeVisible();
    await page.keyboard.type(' to the end');
    await expect(message(page)).toHaveValue('Mid-sentence goes on to the end');
    await choice('Answer the decision').click();
    const answer = pane(page).getByLabel('Your answer', { exact: true });
    await expect(answer).toBeFocused();
    await page.keyboard.type('About the second');
    await ask('Third?', ['Three']);
    await expect(choice('Three')).toBeVisible();
    await page.keyboard.type(' only');
    await expect(answer, 'the words stay whole').toHaveValue('About the second only');
    await expect(choice('Send answer ↗'), 'an answer never runs on into another question').toBeDisabled();
    await expect(pane(page).getByText('A new question replaced this decision.')).toBeVisible();
    await choice('Answer the new question').click();
    await expect(answer).toHaveValue('About the second only');
    await expect(choice('Send answer ↗')).toBeEnabled();
    await expect(pane(page).locator('.target')).toContainText('Third?');
  } finally { await f.close(); }
});

test('a choice shows the written answer it carries before it is sent', async ({ page }) => {
  const f = await started(page, ['Alpha plan']);
  try {
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Now?', options: ['Later'], respondent: 'commander', affects: [], supersedes: null });
    await open(page, 'Alpha plan');
    await toAnswer(page);
    const answer = pane(page).getByLabel('Your answer', { exact: true }), later = pane(page).getByRole('button', { name: 'Later', exact: true });
    const state = async () => (await f.state()).questions.find(q => q.thread === thread)?.state;
    await answer.fill('Forgotten words');
    await pane(page).getByRole('button', { name: 'Write a message', exact: true }).click();
    await expect(answer).toHaveCount(0);
    await (await stood(later)).click();
    await expect(answer).toHaveValue('Forgotten words');
    await expect(pane(page).getByText('What you wrote here goes with your choice.')).toBeVisible();
    expect(await state()).toBe('yours');
    await (await stood(later)).click();
    await expect.poll(state).toBe('answered');
    expect((await f.state()).comments.at(-1)!.body).toBe('Later\n\nForgotten words');
  } finally { await f.close(); }
});

for (const answer of ['', 'Typed last']) test(`the send keys on ${answer ? 'a written' : 'an empty'} answer send everything written and leave the decision open`, async ({ page }) => {
  const f = await started(page, ['Alpha plan']);
  try {
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    await open(page, 'Alpha plan');
    for (const body of ['Written first', 'Written second']) {
      await message(page).fill(body);
      await message(page).press('Control+Enter');
      await expect(kept(page).filter({ hasText: body })).toHaveCount(1);
    }
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Review the whole page?', options: ['Review now', 'Later'], respondent: 'commander', affects: [], supersedes: null });
    const field = pane(page).getByLabel('Your answer', { exact: true });
    await toAnswer(page);
    await field.fill(answer);
    await field.press('Control+Shift+Enter');
    const expected = ['Alpha plan', 'Written first', 'Written second', ...answer ? [answer] : []];
    await expect.poll(async () => (await f.state()).comments.filter(c => c.thread === thread && c.actor === 'commander').map(c => c.body)).toEqual(expected);
    await expect(field).toHaveValue('');
    const state = await f.state();
    expect(state.questions.find(q => q.thread === thread)?.state).toBe('yours');
    expect(state.drafts).toEqual([]);
  } finally { await f.close(); }
});

test('an answer the workspace could not keep stays in its input and nothing is sent', async ({ page }) => {
  const f = await started(page, ['Alpha plan']);
  try {
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Now?', options: ['Later'], respondent: 'commander', affects: [], supersedes: null });
    await open(page, 'Alpha plan');
    await toAnswer(page);
    await page.route('**/api/drafts/**', route => route.fulfill({ status: 500, json: { error: 'No room' } }));
    const field = pane(page).getByLabel('Your answer', { exact: true });
    await field.fill('Still mine');
    await field.press('Control+Shift+Enter');
    await expect(pane(page).getByText('The written message was not kept; it is still in its input.')).toBeVisible();
    await expect(field).toHaveValue('Still mine');
    expect((await f.state()).comments.filter(c => c.thread === thread && c.actor === 'commander')).toHaveLength(1);
  } finally { await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
});

for (const [width, height, touch] of [[390, 844, true], [1280, 800, false]] as const) test.describe(`an image on its way at ${width}px`, () => {
  test.use({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
  test('a choice waits for the image attached to its answer, also while the answer is out of sight', async ({ page }, info) => {
    const f = await started(page, ['Alpha plan']);
    let arrive = () => {};
    try {
      const thread = (await f.state()).comments[0].thread;
      await f.enroll();
      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Now?', options: ['Later'], respondent: 'commander', affects: [], supersedes: null });
      await open(page, 'Alpha plan');
      await toAnswer(page);
      const held = new Promise<void>(done => { arrive = done; });
      await page.route('**/api/images', async route => { await held; await route.continue(); });
      const later = pane(page).getByRole('button', { name: 'Later', exact: true });
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await expect(later).toBeDisabled();
      await pane(page).getByRole('button', { name: 'Write a message', exact: true }).click();
      await expect(later).toBeDisabled();
      await expect(pane(page).getByText('The choices wait for the image on your answer')).toBeVisible();
      await expect(pane(page).getByRole('button', { name: 'Answer the decision · not sent yet', exact: true })).toBeVisible();
      await shot(page, info, `w${width}-choice-waits-for-image`);
      arrive();
      await expect(later).toBeEnabled();
      await (await stood(later)).click();
      await expect(pane(page).locator('[data-decision-composer] .thumb img')).toBeVisible();
      await (await stood(later)).click();
      await expect.poll(async () => (await f.state()).questions.find(q => q.thread === thread)?.state).toBe('answered');
      expect((await f.state()).comments.at(-1)).toMatchObject({ body: 'Later', images: [expect.anything()] });
    } finally { arrive(); await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });

  test('an image that failed to arrive is told before a choice goes without it', async ({ page }) => {
    const f = await started(page, ['Alpha plan']);
    let fail = () => {};
    try {
      const thread = (await f.state()).comments[0].thread;
      await f.enroll();
      await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Now?', options: ['Later'], respondent: 'commander', affects: [], supersedes: null });
      await open(page, 'Alpha plan');
      await toAnswer(page);
      const held = new Promise<void>(done => { fail = done; });
      await page.route('**/api/images', async route => { await held; await route.fulfill({ status: 500, json: { error: 'Image store is full' } }); });
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await pane(page).getByRole('button', { name: 'Write a message', exact: true }).click();
      fail();
      await expect(pane(page).getByRole('button', { name: 'Answer the decision · needs a look', exact: true })).toBeVisible();
      await (await stood(pane(page).getByRole('button', { name: 'Later', exact: true }))).click();
      await expect(pane(page).locator('[data-decision-composer] [data-notice="question-problem"]')).toBeVisible();
      expect((await f.state()).questions.find(q => q.thread === thread)?.state).toBe('yours');
    } finally { fail(); await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });
});

const answerInput = (page: Page) => pane(page).getByLabel('Your answer', { exact: true });
const choice = (page: Page) => pane(page).getByRole('button', { name: 'Ship now', exact: true });
const answerSend = (page: Page) => pane(page).getByRole('button', { name: 'Send answer ↗', exact: true });
const press = (page: Page, name: string) => pane(page).getByRole('button', { name, exact: true }).click();
const theInput = (page: Page) => pane(page).locator('form.composer textarea.text').elementHandle();
const isInput = (page: Page, element: Awaited<ReturnType<typeof theInput>>) => page.evaluate(before => document.activeElement === before, element);

async function conversation(page: Page, bodies = ['Alpha plan']) {
  const f = await started(page, bodies);
  const thread = (await f.state()).comments[0].thread;
  await f.enroll();
  const ask = async (body = 'Ship it now?', options = ['Ship now', 'Later'], supersedes: string | null = null) => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body, options, respondent: 'commander', affects: [], supersedes }) as { key: string }).key;
  const closed = async (question: string) => {
    await f.apply('commander', { operation: 'answer', thread, question, basis: (await f.state()).questions.find(q => q.id === question)!.response_basis, body: 'Later' });
    await expect(choice(page)).toHaveCount(0);
  };
  const said = async () => (await f.state()).comments.filter(c => c.thread === thread && c.actor === 'commander').map(c => c.body);
  const decision = async () => (await f.state()).questions.findLast(q => q.thread === thread)?.state;
  return { f, thread, ask, closed, said, decision };
}

for (const [width, height, touch] of [[390, 844, true], [1280, 800, false]] as const) test.describe(`only the person turns the input at ${width}px`, () => {
  test.use({ viewport: { width, height }, hasTouch: touch, isMobile: touch });
  const at = (page: Page, box: { x: number; y: number; width: number; height: number }) => touch ? page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2) : page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  const write = async (page: Page, words: string) => { if (touch) await answerInput(page).tap(); await answerInput(page).fill(words); };
  const type = async (page: Page, letters: string) => { for (const letter of letters) if (touch) await page.getByRole('group', { name: 'Virtual keyboard' }).getByRole('button', { name: letter, exact: true }).tap(); else await page.keyboard.type(letter); };
  const hide = async (page: Page) => { if (touch) await press(page, 'Hide keyboard'); else await answerInput(page).blur(); };

  for (const typed of ['', 'Thanks, ']) test(`words typed and sent where Message was stay a message when a decision arrives over ${typed ? 'a draft' : 'an empty input'}`, async ({ page }, info) => {
    const { f, ask, said, decision } = await conversation(page);
    try {
      await open(page, 'Alpha plan');
      await message(page).fill(typed);
      await message(page).blur();
      const field = await box(message(page));
      await ask();
      const control = pane(page).getByRole('button', { name: 'Answer the decision', exact: true });
      await expect(control).toBeVisible();
      await expect(pane(page).getByRole('status').filter({ hasText: 'Ship it now?' })).toBeVisible();
      expect((await box(control)).height).toBeGreaterThanOrEqual(touch ? 44 : 30);
      expect((await box(control)).width).toBeGreaterThan((await box(message(page))).width - 40);
      await shot(page, info, `w${width}-message-target`);
      await at(page, field);
      await expect(message(page)).toBeFocused();
      await expect(control, 'also while the keyboard is open').toBeInViewport({ ratio: 1 });
      await type(page, 'ok');
      await at(page, await box(send(page)));
      await expect.poll(said).toEqual(['Alpha plan', `${typed}ok`]);
      expect(await decision()).toBe('yours');
    } finally { await f.close(); }
  });

  for (const how of ['answered', 'superseded']) test(`an answer being typed keeps its words, cursor and keyboard when its decision is ${how} elsewhere`, async ({ page }, info) => {
    const { f, ask, closed, said } = await conversation(page);
    try {
      const question = await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await expect(pane(page).locator('.target')).toContainText('Ship it now?');
      await shot(page, info, `w${width}-decision-target`);
      await write(page, 'because');
      const element = await theInput(page), place = await box(answerSend(page));
      if (how === 'answered') await closed(question);
      else await ask('Ship it tomorrow?', ['Tomorrow'], question);
      const told = pane(page).getByRole('status').filter({ hasText: how === 'answered' ? 'This decision is answered.' : 'A new question replaced this decision.' });
      await expect(told).toBeVisible();
      expect(await isInput(page, element)).toBe(true);
      await type(page, 'so');
      await expect(answerInput(page)).toHaveValue('becauseso');
      if (touch) await expect(page.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible();
      await shot(page, info, `w${width}-closed-target-${how}`);
      await at(page, place);
      const before = how === 'answered' ? ['Alpha plan', 'Later'] : ['Alpha plan'];
      expect(await said()).toEqual(before);
      await expect(answerSend(page)).toBeDisabled();
      if (how === 'superseded') {
        await expect(pane(page).locator('.target')).toContainText('Closed: Ship it now?');
        await press(page, 'Answer the new question');
        await expect(pane(page).locator('.target')).toContainText('Answering Ship it tomorrow?');
        await expect(answerInput(page)).toHaveValue('becauseso');
        expect(await said()).toEqual(before);
      } else {
        await press(page, 'Send as a message');
        await expect.poll(said).toEqual([...before, 'becauseso']);
        await expect(message(page)).toHaveValue('');
        await expect(pane(page).locator('.target, .closed-target')).toHaveCount(0);
      }
    } finally { await f.close(); }
  });

  test('words left for a decision that closes stay reachable, also after a reload', async ({ page }) => {
    const { f, ask, closed, said } = await conversation(page);
    try {
      const question = await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await write(page, 'Because of cost');
      await hide(page);
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await expect(pane(page).locator('.thumb img')).toBeVisible();
      await press(page, 'Write a message');
      await expect(pane(page).locator('.thumb')).toHaveCount(0);
      await message(page).fill('A plain message');
      await closed(question);
      await expect(message(page)).toHaveValue('A plain message');
      await page.reload();
      await expect(message(page)).toHaveValue('A plain message');
      await press(page, 'Words for a closed decision · not sent yet');
      await expect(answerInput(page)).toHaveValue('Because of cost');
      await expect(pane(page).locator('.thumb img')).toBeVisible();
      await page.reload();
      await expect(answerInput(page), 'the page comes back as the person left it').toHaveValue('Because of cost');
      await press(page, 'Message · not sent yet');
      await expect(message(page)).toHaveValue('A plain message');
      expect(await said()).toEqual(['Alpha plan', 'Later']);
    } finally { await f.close(); }
  });

  const twice = async (page: Page, target: Locator) => { const place = await box(target); await at(page, place); await page.waitForTimeout(250); await at(page, place); };
  const quiet = (page: Page) => page.waitForTimeout(1500);

  test('reload and Back keep the input on what the person last chose, and a decision opened anew turns it again', async ({ page }) => {
    const { f, ask, said, decision } = await conversation(page, ['Alpha plan', 'Beta plan']);
    try {
      const question = await ask();
      await open(page, 'Alpha plan');
      const plain = page.url(), named = `${plain}?decision=${question}`;
      await page.goto(named);
      await expect(answerInput(page)).toBeVisible();
      await press(page, 'Close conversation');
      await open(page, 'Alpha plan');
      await message(page).fill('For main: ');
      await message(page).blur();
      await page.goBack();
      await page.goBack();
      await expect(message(page), 'an address opened before the choice does not undo it').toHaveValue('For main: ');
      expect(page.url()).toBe(plain);
      await page.goto(named);
      await expect(answerInput(page), 'a link opened anew does').toBeVisible();
      await toMessage(page);
      expect(page.url()).toBe(plain);
      await page.reload();
      await expect(message(page)).toHaveValue('For main: ');
      await at(page, await box(message(page)));
      await message(page).press('End');
      await page.keyboard.type('what does it cost?');
      await send(page).click();
      await expect.poll(said).toEqual(['Alpha plan', 'For main: what does it cost?']);
      expect(await decision()).toBe('yours');
      await page.goto(named);
      await answerInput(page).fill('Only for Alpha');
      await answerInput(page).blur();
      await press(page, 'Close conversation');
      await open(page, 'Beta plan');
      await page.goto(`${page.url()}?decision=${question}`);
      await expect(message(page), "another conversation's decision brings none of its words").toHaveValue('');
      await expect(answerInput(page)).toHaveCount(0);
      await page.goto(named);
      await expect(answerInput(page)).toHaveValue('Only for Alpha');
    } finally { await f.close(); }
  });

  for (const how of ['Send answer ↗', 'Later', 'Comment', 'Send'] as const) test(`a double tap on ${how} sends once and nothing else`, async ({ page }, info) => {
    const { f, thread, ask, said, decision } = await conversation(page, ['Alpha plan', 'Beta plan']);
    try {
      const other = (await f.state()).threads.find(t => t.id !== thread)!.id;
      await ask();
      await open(page, 'Alpha plan');
      if (how !== 'Send') {
        await f.keep('commander', '0f8fad5b-d9cb-469f-a165-70867728950e', 0, { operation: 'comment', thread: other, body: 'Written elsewhere' });
        await message(page).fill('UNFINISHED');
      }
      await toAnswer(page);
      await write(page, 'Because');
      if (how === 'Send') { await hide(page); await toMessage(page); await message(page).fill('Because'); }
      const pressed = pane(page).getByRole('button', { name: how, exact: true });
      await expect(pressed).toBeEnabled();
      // The keyboard has just moved the choices, and a choice counts only once it has stood still.
      if (how === 'Later') await stood(pressed);
      await twice(page, pressed);
      await quiet(page);
      expect(await said()).toEqual(['Alpha plan', how === 'Later' ? 'Later\n\nBecause' : 'Because']);
      expect((await f.state()).comments.filter(c => c.thread === other && c.actor === 'commander')).toHaveLength(1);
      const answered = how === 'Send answer ↗' || how === 'Later';
      expect(await decision()).toBe(answered ? 'answered' : 'yours');
      if (how === 'Send') { await expect(message(page)).toHaveValue(''); return; }
      if (answered) {
        await expect(answerInput(page)).toHaveCount(0);
        await expect(pane(page).locator('.target, .closed-target')).toHaveCount(0);
      } else {
        await expect(answerInput(page)).toHaveValue('');
        if (await pane(page).getByRole('button', { name: 'Hide keyboard', exact: true }).count()) await hide(page);
        await toMessage(page);
      }
      await expect(message(page), 'the draft kept apart is back and unsent').toHaveValue('UNFINISHED');
      await message(page).fill('');
      await shot(page, info, `w${width}-after-${how.split(' ')[0]!.toLowerCase()}`);
      if (answered) {
        await ask('And the next one?');
        await expect(pane(page).getByRole('button', { name: 'Answer the decision', exact: true }), 'a later decision is offered again').toHaveAccessibleDescription('And the next one?');
        await expect(message(page)).toBeVisible();
      }
    } finally { await f.close(); }
  });

  test('words typed while the answer is on its way keep the input on the decision, which says that it is over', async ({ page }) => {
    const { f, ask, said } = await conversation(page);
    try {
      await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await write(page, 'Because');
      let arrive = () => {};
      const held = new Promise<void>(done => { arrive = done; });
      await page.route('**/api/commands', async route => { const response = await route.fetch(); await held; await route.fulfill({ response }); }, { times: 1 });
      await press(page, 'Send answer ↗');
      await answerInput(page).fill('A second thought');
      arrive();
      await expect(pane(page).getByText('This decision is answered.')).toBeVisible();
      await expect(pane(page).locator('.target')).toContainText('Answered: Ship it now?');
      await expect(answerInput(page)).toHaveValue('A second thought');
      await expect(answerSend(page)).toBeDisabled();
      await answerInput(page).fill('');
      await expect(answerInput(page)).toHaveAttribute('placeholder', 'Write a message to continue.');
      expect((await box(answerInput(page))).height, 'the placeholder takes one line').toBeLessThan(60);
      expect(await said()).toEqual(['Alpha plan', 'Because']);
    } finally { await f.closeRouted(page); }
  });

  test('a double tap on the control that turns the input turns it once', async ({ page }) => {
    const { f, ask } = await conversation(page);
    try {
      await ask();
      await open(page, 'Alpha plan');
      const answer = pane(page).getByRole('button', { name: 'Answer the decision', exact: true }), back = pane(page).getByRole('button', { name: 'Write a message', exact: true });
      await expect(answer).toBeEnabled();
      await twice(page, answer);
      await expect(back).toBeEnabled();
      await twice(page, back);
      await expect(answer).toBeEnabled();
      await expect(message(page)).toBeVisible();
    } finally { await f.close(); }
  });

  test('a tap that opens a conversation cannot also send or choose what appears under it', async ({ page }) => {
    const { f, ask, said, decision } = await conversation(page);
    try {
      await ask();
      await open(page, 'Alpha plan');
      await message(page).fill('UNFINISHED');
      await expect(choice(page)).toBeAttached();
      await press(page, 'Close conversation');
      const note = page.getByRole('button', { name: 'Open conversation: Alpha plan', exact: true }).or(page.getByRole('link', { name: 'Open conversation: Alpha plan', exact: true }));
      const met = await note.evaluate(async el => {
        (el as HTMLElement).click();
        for (;;) {
          const found = [...document.querySelectorAll<HTMLButtonElement>('.pane > .composer .send, .pane .options button')];
          if (found.length === 3) { const off = found.map(button => button.matches('.send') && button.disabled); for (const button of found) button.click(); return off; }
          await new Promise(requestAnimationFrame);
        }
      });
      expect(met.filter(Boolean)).toHaveLength(1);
      await expect(pane(page).getByText('The page just moved. Choose again.')).toBeVisible();
      await expect(send(page)).toBeEnabled();
      await quiet(page);
      expect(await said()).toEqual(['Alpha plan']);
      expect(await decision()).toBe('yours');
    } finally { await f.close(); }
  });

  test('words sent for a decision are never called unsent, whoever sent them and wherever the input is', async ({ page }) => {
    const { f, ask, said } = await conversation(page);
    try {
      let question = await ask();
      await open(page, 'Alpha plan');
      const settled = async () => { await expect(answerInput(page)).toHaveCount(0); await expect(pane(page).getByRole('button', { name: /not sent yet/ })).toHaveCount(0); };
      // The input turns away while the answer is on its way.
      await toAnswer(page);
      await answerInput(page).fill('First reason');
      let arrive = () => {};
      const held = new Promise<void>(done => { arrive = done; });
      await page.route('**/api/commands', async route => { const response = await route.fetch(); await held; await route.fulfill({ response }); }, { times: 1 });
      await press(page, 'Send answer ↗');
      await toMessage(page);
      arrive();
      await expect(choice(page)).toHaveCount(0);
      await settled();
      // A comment whose receipt was lost is retried after the input turned away.
      question = await ask('Second?');
      await toAnswer(page);
      await answerInput(page).fill('Second reason');
      await page.route('**/api/commands', async route => { await route.fetch(); await route.abort('connectionreset'); }, { times: 1 });
      await press(page, 'Comment');
      const retry = pane(page).getByRole('button', { name: 'Retry saved submission', exact: true });
      await expect(retry).toBeVisible();
      await toMessage(page);
      await retry.click();
      await expect(retry).toHaveCount(0);
      await settled();
      // The installed page kept the words that went with a choice.
      await (await stood(pane(page).getByRole('button', { name: 'Later', exact: true }))).click();
      await expect(choice(page)).toHaveCount(0);
      await page.evaluate(key => localStorage.setItem(key, 'Later'), `ac.answer.${question}`);
      await page.reload();
      await expect(message(page)).toBeVisible();
      await settled();
      await page.evaluate(key => localStorage.setItem(key, 'Never sent'), `ac.answer.${question}`);
      await page.reload();
      await expect(pane(page).getByRole('button', { name: 'Words for a closed decision · not sent yet', exact: true })).toBeVisible();
      expect(await said()).toEqual(['Alpha plan', 'First reason', 'Second reason', 'Later']);
    } finally { await f.closeRouted(page); }
  });

  test('only the question that replaced a decision takes its words, and the keyboard leaves no way to turn by accident', async ({ page }, info) => {
    const { f, ask, closed } = await conversation(page);
    try {
      const question = await ask('이번 분기 안에 결제 화면을 새 구조로 옮기면서 저장된 카드 정보를 그대로 유지할지 결정해 주세요.');
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await write(page, 'because');
      const input = await box(answerInput(page));
      if (touch) {
        await expect(pane(page).getByRole('button', { name: /^(Write a message|Message · )/ })).toHaveCount(0);
        for (const [x, y] of [[input.width - 50, 2], [input.width - 50, -8], [50, -8]] as const) { await page.touchscreen.tap(input.x + x, input.y + y); await expect(answerInput(page)).toHaveValue('because'); }
        await shot(page, info, `w${width}-answer-keyboard`);
      } else expect((await box(pane(page).getByRole('button', { name: 'Write a message', exact: true }))).y).toBeLessThan(input.y - 40);
      await closed(question);
      await ask('An unrelated question?', ['Yes']);
      await expect(pane(page).getByRole('button', { name: 'Yes', exact: true })).toBeAttached();
      await expect(pane(page).getByRole('button', { name: 'Send as a message', exact: true })).toBeVisible();
      await expect(pane(page).getByRole('button', { name: 'Answer the new question', exact: true })).toHaveCount(0);
    } finally { await f.close(); }
  });

  test('an answer sent as its decision closes elsewhere is refused with its words kept', async ({ page }) => {
    const { f, ask, thread, said } = await conversation(page);
    try {
      const question = await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await write(page, 'Because of cost');
      await page.route('**/api/commands', async route => {
        await f.apply('commander', { operation: 'answer', thread, question, basis: (await f.state()).questions.find(q => q.id === question)!.response_basis, body: 'Later' });
        await route.continue();
      }, { times: 1 });
      await answerSend(page).click();
      await expect(pane(page).getByText('This decision is answered.')).toBeVisible();
      await expect(answerInput(page)).toHaveValue('Because of cost');
      expect(await said()).toEqual(['Alpha plan', 'Later']);
    } finally { await f.closeRouted(page); }
  });

  test('an image on its way stays with its answer when the person leaves the conversation, and one the closing page cut off is told', async ({ page }) => {
    const { f, ask } = await conversation(page, ['Alpha plan', 'Beta plan']);
    let arrive = () => {};
    try {
      await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answerInput(page).fill('For alpha');
      const held = new Promise<void>(done => { arrive = done; });
      let hold = held;
      await page.route('**/api/images', async route => { await hold; await route.continue().catch(() => {}); });
      const files = pane(page).getByLabel('Attach images to the answer', { exact: true });
      await files.setInputFiles(png);
      await expect(pane(page).getByText('Uploading image 1 of 1…')).toBeVisible();
      await press(page, 'Close conversation');
      await open(page, 'Beta plan');
      const uploaded = page.waitForResponse(r => r.url().endsWith('/api/images'));
      arrive();
      await uploaded;
      await expect(message(page)).toHaveValue('');
      await expect(pane(page).locator('.thumb')).toHaveCount(0);
      await press(page, 'Close conversation');
      await open(page, 'Alpha plan');
      await expect(answerInput(page)).toHaveValue('For alpha');
      await expect(pane(page).locator('.thumb img')).toHaveCount(1);
      hold = new Promise(() => {});
      await files.setInputFiles(png);
      await expect(pane(page).getByText('Uploading image 1 of 1…')).toBeVisible();
      await page.reload();
      await expect(pane(page).getByText(/^An image (was still uploading when this page closed|did not reach the workspace)\. Attach it again\.$/)).toBeVisible();
      await expect(pane(page).locator('.thumb img')).toHaveCount(1);
    } finally { arrive(); await page.unrouteAll({ behavior: 'ignoreErrors' }); await f.close(); }
  });
});

test.describe('at a desk', () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  test('an unsent answer stays where the earlier page reads it', async ({ page }) => {
    const { f, ask } = await conversation(page);
    try {
      const question = await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answerInput(page).fill('{ my words }');
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await expect(pane(page).locator('.thumb img')).toBeVisible();
      const stored = () => page.evaluate(id => [localStorage.getItem(`ac.answer.${id}`), JSON.parse(localStorage.getItem(`ac.answer.images.commander.${id}`) ?? '[]').length], question);
      await expect.poll(stored).toEqual(['{ my words }', 1]);
      await page.reload();
      await expect(answerInput(page)).toHaveValue('{ my words }');
      await expect(pane(page).locator('.thumb img')).toBeVisible();
    } finally { await f.close(); }
  });

  test('an answer saved by the earlier page is shown whole when its decision card opens it', async ({ page }) => {
    const { f, ask } = await conversation(page);
    try {
      const question = await ask();
      await page.evaluate(key => localStorage.setItem(key, '42'), `ac.answer.${question}`);
      await page.goto(`${f.origin}/agent-company/`);
      await page.locator(`[data-decision="${question}"] .grounds`).click();
      await expect(answerInput(page)).toHaveValue('42');
      await answerInput(page).press('End');
      await page.keyboard.type(' days');
      await page.reload();
      await expect(answerInput(page)).toHaveValue('42 days');
    } finally { await f.close(); }
  });

  test('what is written while the keyboard and Tokens are open stays whole on a phone, also as a decision arrives or closes', async ({ browser }) => {
    const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    const page = await context.newPage();
    const { f, ask, closed } = await conversation(page);
    const whole = async (stage: string) => {
      await expect(pane(page).locator('form.composer textarea.text'), stage).toBeInViewport({ ratio: 1 });
      const keys = (await page.getByRole('group', { name: 'Virtual keyboard' }).boundingBox())!.y;
      for (const button of await pane(page).locator('form.composer .row button').all()) { const place = (await button.boundingBox())!; expect(place.y + place.height, stage).toBeLessThanOrEqual(keys + 1); }
    };
    try {
      await open(page, 'Alpha plan');
      await message(page).tap();
      await page.getByRole('button', { name: 'Tokens', exact: true }).tap();
      await whole('message');
      const question = await ask();
      await expect(pane(page).getByRole('button', { name: 'Answer the decision', exact: true })).toBeInViewport({ ratio: 1 });
      await whole('decision offered');
      await toAnswer(page);
      await whole('decision target');
      await answerInput(page).fill('Because');
      await closed(question);
      await expect(pane(page).getByText('This decision is answered.')).toBeVisible();
      await whole('closed target');
    } finally { await context.close(); await f.close(); }
  });

  test('a syllable being composed survives a replaced decision', async ({ page }) => {
    const { f, ask } = await conversation(page);
    try {
      const question = await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await expect(answerInput(page)).toBeFocused();
      await page.keyboard.type('비용 ');
      const input = await page.context().newCDPSession(page);
      await input.send('Input.imeSetComposition', { text: '하', selectionStart: 1, selectionEnd: 1 });
      await ask('Instead?', ['Tomorrow'], question);
      await expect(pane(page).getByText('A new question replaced this decision.')).toBeVisible();
      await input.send('Input.insertText', { text: '한' });
      await page.keyboard.type('글');
      await expect(answerInput(page)).toHaveValue('비용 한글');
    } finally { await f.close(); }
  });

  test('Tab keeps every item it reaches clear of the request input', async ({ page }) => {
    const { f, ask } = await conversation(page, longBoard);
    try {
      await ask();
      await page.goto(f.origin + '/agent-company/');
      const request = page.getByRole('textbox', { name: 'New request', exact: true });
      await expect(page.getByRole('button', { name: 'Ship now', exact: true }).or(page.locator('.stage .decision')).first()).toBeVisible();
      await expect(request).toBeVisible();
      await page.locator('.board-content').evaluate(e => { (e as HTMLElement).tabIndex = -1; (e as HTMLElement).focus(); });
      const seen: string[] = [];
      for (let i = 0; i < 80; i++) {
        await page.keyboard.press('Tab');
        const at = await page.evaluate(() => {
          const item = document.activeElement as HTMLElement, box = item.getBoundingClientRect(), form = document.querySelector('.stage > form.composer')!;
          return { inside: !!item.closest('.board-content'), below: Math.round(box.bottom - form.getBoundingClientRect().top), tall: box.height > 300, name: item.getAttribute('aria-label') ?? item.textContent!.trim().slice(0, 40) };
        });
        if (!at.inside) break;
        if (!at.tall) expect(at.below, `${at.name} is above the request input`).toBeLessThanOrEqual(0);
        seen.push(at.name);
      }
      expect(seen.length).toBeGreaterThan(8);
      expect(await page.locator('.stage').evaluate(e => e.scrollTop), 'the items did not all fit').toBeGreaterThan(0);
    } finally { await f.close(); }
  });

  test('a comment whose receipt was lost leaves the answer input once its retry is confirmed', async ({ page, context }) => {
    test.setTimeout(60000);
    const { f, ask, said, decision } = await conversation(page);
    try {
      await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answerInput(page).fill('Because of cost');
      // A second tab that was open all along, with the same words in its input.
      const other = await context.newPage();
      await f.openAuthenticated(other, '/agent-company/other');
      await open(other, 'Alpha plan');
      await toAnswer(other);
      await expect(answerInput(other)).toHaveValue('Because of cost');
      await page.bringToFront();
      await page.route('**/api/commands', async route => { await route.fetch(); await route.abort('connectionreset'); }, { times: 1 });
      await pane(page).getByRole('button', { name: 'Comment', exact: true }).click();
      const retry = pane(page).getByRole('button', { name: 'Retry saved submission', exact: true });
      await expect(answerInput(page)).toHaveValue('Because of cost');
      // The words may already be recorded: nothing takes them out of this input again, in any tab or after a reload.
      const unwritten = async () => {
        await answerInput(page).press('Control+Enter');
        await page.waitForTimeout(500);
        expect((await f.state()).drafts).toEqual([]);
        await expect(answerInput(page)).toHaveValue('Because of cost');
      };
      await unwritten();
      await answerInput(other).press('Control+Enter');
      await expect(pane(other).getByRole('button', { name: 'Retry saved submission', exact: true })).toBeVisible();
      expect((await f.state()).drafts).toEqual([]);
      await other.close();
      await page.route('**/api/commands', route => route.abort('connectionreset'));
      await page.reload();
      await expect(retry).toBeVisible();
      await expect(answerInput(page)).toHaveValue('Because of cost');
      await unwritten();
      await ask('Ship it next week?', ['Yes'], (await f.state()).questions[0]!.id);
      const move = pane(page).getByRole('button', { name: 'Answer the new question', exact: true });
      await turned(page);
      await move.click();
      await expect(pane(page).getByText('Retry the saved submission first.')).toBeVisible();
      // Another identity in this tab neither sees those words nor can send them.
      const sign = (key: string) => page.evaluate(([name, value]) => sessionStorage.setItem(name!, value!), [workspaceAccessKey, key]);
      const codex = readFileSync(join(f.store, 'credentials/fixture-codex.key'), 'utf8').trim();
      let reads = 0;
      await page.route('**/api/identity', route => route.fulfill({ json: { credential: codex } }));
      await page.route('**/api/state', route => route.fulfill({ status: reads++ ? 503 : 401, json: {} }));
      await expect.poll(() => reads, { timeout: 15000 }).toBeGreaterThan(1);
      await expect(retry).toBeDisabled();
      await page.unroute('**/api/identity'); await page.unroute('**/api/state');
      await sign(codex);
      await page.reload();
      await expect(message(page)).toHaveValue('');
      await expect(pane(page).getByRole('button', { name: /Words for a closed decision/ })).toHaveCount(0);
      await sign(f.token);
      await page.reload();
      await expect(retry).toBeVisible();
      await page.unroute('**/api/commands');
      await retry.click();
      await expect(retry).toHaveCount(0);
      await toAnswer(page);
      await expect(answerInput(page)).toHaveValue('');
      // While earlier words are still being written, later ones leave by no other way; when that write fails, both are written once.
      let fail!: () => void;
      const failing = new Promise<void>(done => { fail = done; });
      await page.route('**/api/drafts/*', async route => { await failing; await route.abort('connectionreset'); }, { times: 1 });
      for (const words of ['First words', 'Second words']) { await answerInput(page).fill(words); await answerInput(page).press('Control+Enter'); }
      await pane(page).getByRole('button', { name: 'Comment', exact: true }).click();
      await expect(pane(page).getByText('What you wrote here is still being saved.')).toBeVisible();
      fail();
      await expect.poll(async () => (await f.state()).drafts?.map(draft => draft.command.body)).toEqual(['First words\nSecond words']);
      await expect(answerInput(page)).toHaveValue('');
      expect(await said()).toEqual(['Alpha plan', 'Because of cost']);
      expect(await decision()).toBe('yours');
      // The reason a tab gave for holding its words goes once it has settled that submission.
      await answerInput(page).fill('Once more');
      const late = await context.newPage();
      await f.openAuthenticated(late, '/agent-company/other');
      await open(late, 'Alpha plan');
      await toAnswer(late);
      await page.route('**/api/commands', async route => { await route.fetch(); await route.abort('connectionreset'); }, { times: 1 });
      await pane(page).getByRole('button', { name: 'Comment', exact: true }).click();
      await expect(retry).toBeVisible();
      await pane(late).getByRole('button', { name: 'Comment', exact: true }).click();
      await expect(pane(late).getByText('Retry the saved submission first.')).toBeVisible();
      await page.route('**/api/state', async route => { const response = await route.fetch(); return route.request().headers()['ac-refresh'] && response.status() === 200 ? route.fulfill({ json: { ...await response.json(), comments: [], message_state: undefined, screen_pending: true } }) : route.fulfill({ response }); });
      await pane(late).getByRole('button', { name: 'Retry saved submission', exact: true }).click();
      await expect(pane(late).getByText('Retry the saved submission first.')).toHaveCount(0);
      // The next read settles it in the first tab too, also while its refreshes arrive in parts.
      await expect(retry).toHaveCount(0);
      await expect(answerInput(page)).toHaveValue('');
      await page.unroute('**/api/state');
      // Words refused in one tab and sent again there do not go out a second time from the other.
      let tries = 0;
      await page.route('**/api/commands', route => ++tries === 1 ? route.abort() : tries === 2 ? route.fulfill({ status: 403, json: { error: 'Not now' } }) : route.continue());
      for (const tab of [page, late]) { await answerInput(tab).fill('Only once'); await pane(tab).getByRole('button', { name: 'Comment', exact: true }).click(); await expect(pane(tab).getByRole('button', { name: 'Retry saved submission', exact: true })).toBeVisible(); }
      await retry.click();
      await expect(retry).toHaveCount(0);
      await pane(page).getByRole('button', { name: 'Comment', exact: true }).click();
      await expect.poll(said).toEqual(['Alpha plan', 'Because of cost', 'Once more', 'Only once']);
      await expect(pane(late).getByRole('button', { name: 'Retry saved submission', exact: true })).toHaveCount(0);
      await late.waitForTimeout(500);
      expect(await said()).toEqual(['Alpha plan', 'Because of cost', 'Once more', 'Only once']);
    } finally { await f.closeRouted(page); }
  });

  test('an answer without a receipt is called unconfirmed, not refused, and its retry closes the decision', async ({ page }) => {
    const { f, ask, decision } = await conversation(page);
    try {
      await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answerInput(page).fill('Because of cost');
      await page.route('**/api/commands', route => route.abort('connectionrefused'), { times: 1 });
      await answerSend(page).click();
      await expect(pane(page).getByText('This change is not confirmed saved.')).toBeVisible();
      await expect(pane(page).getByText('The workspace refused it')).toHaveCount(0);
      await expect(answerInput(page)).toHaveValue('Because of cost');
      await pane(page).getByRole('button', { name: 'Retry saved submission', exact: true }).click();
      await expect.poll(decision).toBe('answered');
      await expect(message(page)).toHaveValue('');
      await expect(answerInput(page)).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });

  test('Ctrl+Enter in the answer input keeps the words as a written message and sends nothing', async ({ page }) => {
    const { f, ask, said, decision } = await conversation(page);
    try {
      await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answerInput(page).fill('Because of cost');
      await answerInput(page).press('Control+Enter');
      await expect(kept(page).filter({ hasText: 'Because of cost' })).toBeVisible();
      await expect(answerInput(page)).toBeFocused();
      await expect(answerInput(page)).toHaveValue('');
      expect(await said()).toEqual(['Alpha plan']);
      expect(await decision()).toBe('yours');
    } finally { await f.close(); }
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('news from elsewhere leaves the conversation where the reader scrolled it with the keyboard open', async ({ page }) => {
    const { f, thread, ask } = await conversation(page, ['Alpha plan', 'Beta plan']);
    try {
      const other = (await f.state()).threads.find(t => t.id !== thread)!.id;
      for (let i = 0; i < 12; i++) await f.apply('fixture-codex', { operation: 'comment', thread, body: `Message ${i}. ${'Some words to read here. '.repeat(12)}` });
      await ask();
      await open(page, 'Alpha plan');
      await toAnswer(page);
      await answerInput(page).tap();
      await expect(page.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible();
      await expect(choice(page)).toBeInViewport({ ratio: 1 });
      const body = pane(page).locator('.pane-body');
      const place = () => body.evaluate(e => e.scrollTop);
      const bottom = await place();
      await body.evaluate(e => e.scrollBy(0, -600));
      await expect.poll(place).toBeLessThan(bottom - 500);
      const read = await place();
      for (const news of ['First news', 'Second news']) {
        const drawn = page.waitForResponse(async r => r.url().endsWith('/api/state') && r.status() === 200 && (await r.text()).includes(news));
        await f.apply('fixture-codex', { operation: 'comment', thread: other, body: news });
        await drawn;
        await page.waitForTimeout(500);
        expect(await place(), news).toBe(read);
      }
      await expect(answerInput(page)).toBeFocused();
    } finally { await f.close(); }
  });
});

/** A control of the input a finger can reach: wholly on the screen, above the keyboard, with nothing over it. */
const reachable = (target: Locator) => target.evaluate(el => {
  const r = el.getBoundingClientRect(), keys = document.querySelector('[role=group][aria-label="Virtual keyboard"]')?.getBoundingClientRect();
  const floor = Math.min(innerHeight, keys?.height ? keys.top : innerHeight);
  return r.height > 0 && r.top >= 0 && r.bottom <= floor + 0.5 && [r.top + 3, r.top + r.height / 2, r.bottom - 3].every(y => el.contains(document.elementFromPoint(r.left + r.width / 2, y)));
});

test.describe('saved words above the one input', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('every notice and state together leaves the input and Send wholly visible over the keyboard', async ({ page }) => {
    test.setTimeout(480000);
    const { f, thread, ask, closed } = await conversation(page);
    try {
      await open(page, 'Alpha plan');
      const form = pane(page).locator('form.composer'), input = form.locator('textarea.text'), submit = form.locator('button.send');
      const keys = page.getByRole('group', { name: 'Virtual keyboard' });
      const hideKeys = async () => { const button = page.getByRole('button', { name: 'Hide keyboard' }); if (await button.first().isVisible()) await button.first().tap(); };
      const long = 'A long line of words. '.repeat(30);
      const eight = Array.from({ length: 8 }, (_, i) => ({ ...png, name: `${i}.png` }));
      const sizes = [[320, 568], [375, 553], [390, 400], [390, 501], [390, 560], [390, 664], [390, 844], [844, 390], [932, 430]] as const;
      const table = async (state: string, typing = input) => {
        for (const [width, height] of sizes) {
          await hideKeys();
          await page.setViewportSize({ width, height });
          await typing.tap();
          await expect(keys).toBeVisible();
          // The page sizes itself to what the keyboard leaves over several frames.
          await page.waitForTimeout(900);
          expect.soft([await reachable(input), await reachable(submit)], `${state} at ${width}x${height}`).toEqual([true, true]);
          if (typing !== input) expect.soft((await form.locator('.above').boundingBox())!.height, `${state}: room for the editor at ${width}x${height}`).toBeGreaterThanOrEqual(44);
          expect.soft((await input.boundingBox())!.width / (await form.boundingBox())!.width, `${state}: the input's width at ${width}x${height}`).toBeGreaterThanOrEqual(0.5);
        }
        await hideKeys();
        await page.setViewportSize({ width: 390, height: 844 });
      };
      // A notice that has just appeared is on the screen without the person looking for it.
      const shown = (notice: Locator) => expect.poll(() => notice.evaluate(el => { const r = el.getBoundingClientRect(), region = el.closest('.above')!.getBoundingClientRect(); return Math.min(r.bottom, region.bottom) - Math.max(r.top, region.top); })).toBeGreaterThan(12);
      const leave = async () => {
        const question = await ask('Left behind?');
        await toAnswer(page);
        await input.fill('Words left for it');
        await input.blur();
        await hideKeys();
        await toMessage(page);
        await hideKeys();
        await closed(question);
        await turned(page);
      };
      // A notice about what was just done is read whole over the keyboard, also when the words being typed fill the input.
      await page.setViewportSize({ width: 375, height: 553 });
      await input.fill('A typed line\n'.repeat(6));
      await input.tap();
      await page.route('**/api/images', route => route.fulfill({ status: 400, contentType: 'application/json', body: JSON.stringify({ error: 'This picture could not be read.' }) }), { times: 1 });
      await form.getByLabel('Attach images', { exact: true }).setInputFiles(png);
      const told = form.locator('.stack > .problem');
      await expect(told).toBeVisible();
      await page.waitForTimeout(900);
      expect.soft([await reachable(told), await reachable(input), await reachable(submit)], 'a refused image at 375x553').toEqual([true, true, true]);
      await told.getByRole('button', { name: 'Dismiss', exact: true }).tap();
      await input.fill('');
      await hideKeys();
      await page.setViewportSize({ width: 390, height: 844 });
      await leave();
      await leave();
      await ask('And the open one?');
      await expect(pane(page).getByRole('button', { name: 'Answer the decision', exact: true })).toBeVisible();
      const write = async (n: number) => {
        await message(page).fill(`Written ${n} ${long}`);
        await form.getByRole('button', { name: 'Write', exact: true }).click();
        await expect(message(page)).toHaveValue('');
      };
      await write(0);
      await message(page).blur();
      await table('one written message and a saved row');
      for (let n = 1; n < 10; n++) await write(n);
      await form.getByLabel('Attach images', { exact: true }).setInputFiles(eight);
      await expect(form.locator('.thumb img')).toHaveCount(8);
      await message(page).fill(long);
      await message(page).blur();
      await table('10 saved, 8 images, long text');

      await pane(page).getByRole('button', { name: 'Edit', exact: true }).last().scrollIntoViewIfNeeded();
      await pane(page).getByRole('group', { name: 'Written message', exact: true }).last().getByRole('button', { name: 'Edit', exact: true }).tap();
      const editor = pane(page).getByRole('textbox', { name: 'Edit written message', exact: true });
      await table('editing a written message', editor);
      await pane(page).getByRole('button', { name: 'Cancel', exact: true }).tap();

      // A closed decision the input is still turned to, with words and images of its own.
      const refused = await ask('Turned to and then closed?');
      await toAnswer(page);
      await input.fill(long);
      await input.blur();
      await form.getByLabel('Attach images to the answer', { exact: true }).setInputFiles(eight);
      await expect(form.locator('.thumb img')).toHaveCount(8);
      await hideKeys();
      await closed(refused);
      await expect(pane(page).getByRole('button', { name: 'Send as a message', exact: true })).toBeVisible();
      await table('closed decision');
      await page.setViewportSize({ width: 390, height: 400 });
      await page.waitForTimeout(900);
      expect.soft([await reachable(input), await reachable(submit)], 'closed decision with a saved row, keyboard down at 390x400').toEqual([true, true]);
      await page.setViewportSize({ width: 390, height: 844 });
      await page.route('**/api/commands', route => route.fulfill({ status: 400, contentType: 'application/json', body: JSON.stringify({ error: long.repeat(4) }) }));
      await page.route('**/api/images', route => route.fulfill({ status: 400, contentType: 'application/json', body: JSON.stringify({ error: long.repeat(4) }) }));
      await form.getByRole('button', { name: 'Remove attached image' }).first().tap();
      await form.getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await expect(form.locator('.stack > .problem').last()).toContainText('A long line of words.');
      await shown(form.locator('.stack > .problem').last());
      await table('closed decision, long error');
      await page.unroute('**/api/commands');
      await page.route('**/api/commands', route => route.abort());
      await pane(page).getByRole('button', { name: 'Send as a message', exact: true }).tap();
      await expect(form.locator('.recovery')).toBeVisible();
      await shown(form.locator('.recovery'));
      await table('closed decision, long error, unconfirmed send');
      await page.route('**/api/**', route => route.abort());
      await page.waitForTimeout(25000);
      await table('closed decision, long error, unconfirmed send, offline');
      expect((await f.state()).threads.some(t => t.id === thread)).toBe(true);
    } finally { await f.close(); }
  });

  test('a double tap on the folded row only opens the list', async ({ page }) => {
    const { f, ask, closed } = await conversation(page);
    try {
      await open(page, 'Alpha plan');
      const hideKeys = async () => { const button = pane(page).getByRole('button', { name: 'Hide keyboard' }); if (await button.isVisible()) await button.tap(); };
      for (let n = 0; n < 2; n++) {
        const question = await ask(`Question ${n}?`);
        await toAnswer(page);
        await pane(page).getByRole('textbox', { name: 'Your answer', exact: true }).fill(`Words for question ${n}`);
        await pane(page).getByRole('textbox', { name: 'Your answer', exact: true }).blur();
        await hideKeys();
        await toMessage(page);
        await hideKeys();
        await closed(question);
        await turned(page);
      }
      const fold = pane(page).getByRole('button', { name: '2 unsent drafts' });
      const place = await box(fold);
      await page.touchscreen.tap(place.x + place.width / 2, place.y + place.height / 2);
      await page.waitForTimeout(120);
      await page.touchscreen.tap(place.x + place.width / 2, place.y + place.height / 2);
      await page.waitForTimeout(900);
      await expect(message(page), 'the second tap chose nothing').toBeVisible();
      await expect(pane(page).getByRole('list', { name: 'Unsent words' })).toBeVisible();
    } finally { await f.close(); }
  });

  test('any number of unsent report replies takes one row and each still reaches its own report', async ({ page }) => {
    test.setTimeout(240000);
    const f = await started(page);
    try {
      await f.enroll();
      const task = (await f.apply('fixture-codex', { operation: 'open', title: 'Many reports', body: 'Many reports.', requirements: 'Show the words.', session: 'fixture-codex', consumer: 'commander' })).result.object as string;
      const expected = async () => (await f.thread(task)).basis.task!.expected;
      for (let n = 0; n < 10; n++) {
        const take = await f.apply('fixture-codex', { operation: 'take', task, expected: await expected() });
        await f.apply('fixture-codex', { operation: 'report', task, expected: await expected(), sortie: take.result.key, summary: `Result number ${n}.`, evidence: [{ reference: 'fixture', observation: 'Seen.' }], commit: null });
        if (n === 9) break;
        const report = (await f.state()).journal.tasks.find(t => t.id === task)!.reports.at(-1)!.id;
        await f.apply('commander', { operation: 'assess', task, expected: await expected(), report, verdict: 'reject', summary: 'Again.', evidence: [{ reference: 'fixture', observation: 'Not yet.' }] });
      }
      await f.zoom(page, 'Many reports');
      await page.locator(`article[data-thread="${task}"]`).click();
      await turned(page);
      const submit = pane(page).locator('form.composer button.send'), input = pane(page).locator('form.composer textarea.text');
      const keys = page.getByRole('group', { name: 'Virtual keyboard' });
      const rows = pane(page).locator('form.composer .target');
      const fold = pane(page).getByRole('button', { name: /^\d+ unsent replies/ });
      const direct = pane(page).getByRole('button', { name: 'Reply on a report · not sent yet', exact: true });
      let saved = 0;
      for (const count of [0, 1, 2, 4, 10]) {
        for (; saved < count; saved++) {
          await pane(page).getByRole('article', { name: /^Report: / }).filter({ hasText: `Result number ${saved}.` }).getByRole('button', { name: /^Reply on this report/ }).tap();
          const reply = pane(page).getByRole('textbox', { name: 'Your reply on the report', exact: true });
          await turned(page);
          await reply.fill(`Words for result ${saved}`);
          await reply.blur();
          if (await keys.isVisible()) await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
          await toMessage(page);
          if (await keys.isVisible()) await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
          await turned(page);
        }
        await expect(rows, `${count} saved`).toHaveCount(count ? 1 : 0);
      }
      await message(page).fill('');
      // Every saved reply opens from the one row, also on the shortest screen, and goes to its own report.
      await page.setViewportSize({ width: 390, height: 400 });
      for (let left = 10; left > 0; left--) {
        if (left > 1) {
          await fold.tap();
          await expect(fold).toHaveAttribute('aria-expanded', 'true');
          await turned(page);
          await expect.poll(async () => [await reachable(input), await reachable(submit)], { message: `${left} listed` }).toEqual([true, true]);
          await expect(direct).toHaveCount(left);
          await direct.last().tap();
        } else await direct.tap();
        const reply = pane(page).getByRole('textbox', { name: 'Your reply on the report', exact: true });
        await turned(page);
        const words = await reply.inputValue();
        await pane(page).getByRole('button', { name: 'Send reply', exact: true }).tap();
        await expect.poll(async () => {
          const state = await f.state();
          const sent = state.comments.find(c => c.body === words);
          const report = state.journal.tasks.find(t => t.id === task)!.reports.find(r => r.id === sent?.report);
          return report?.summary;
        }).toBe(`Result number ${words.split(' ').at(-1)}.`);
        await expect(reply).toHaveValue('');
        if (await keys.isVisible()) await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
        await toMessage(page);
        if (await keys.isVisible()) await pane(page).getByRole('button', { name: 'Hide keyboard' }).tap();
        await turned(page);
      }
      await expect(rows).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });
});
