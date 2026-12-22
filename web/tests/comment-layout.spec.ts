import { test, expect, type Locator, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { Fixture } from './workspace-fixture.ts';
import { kept, longBoard, message, onScreen, open, pane, send, shot, sizes, started, waiting } from './comment-fixture.ts';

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
      expect((await box(pane(page).locator('.kept-list'))).height, 'what is written scrolls within a bounded block').toBeLessThanOrEqual(191);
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
      await expect(pane(page).locator('.thread-composer .kept-list')).toHaveCSS('background-color', await pane(page).evaluate(el => getComputedStyle(el).backgroundColor));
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
  for (const file of ['Composer.svelte', 'DecisionInput.svelte']) {
    const source = read(file);
    expect(source, `${file} draws through the shared frame`).toContain("import ComposerFrame from './ComposerFrame.svelte'");
    expect(source, `${file} has no form of its own`).not.toContain('<form');
  }
  expect(read('QuestionCard.svelte'), 'the card holds no input of its own').not.toMatch(/<form|<textarea|<AnswerInput/);
});

for (const [width, height, touch] of [[390, 844, true], [1280, 800, false]] as const) {
  test(`a decision's answer takes the conversation's place at the bottom and gives it back, at ${width}px`, async ({ browser }) => {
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
      await expect(answering).toBeVisible();
      // One input at the bottom, in the very place the conversation's was; the conversation's waits with its words.
      await expect(writing).toBeHidden();
      await expect(pane(page).locator('form.composer[aria-label="Message composer"]')).toHaveCount(1);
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
      await pane(page).getByRole('button', { name: 'Later', exact: true }).click();
      await expect.poll(async () => (await f.state()).questions.find(q => q.thread === thread)?.state).toBe('answered');
      await expect(answering).toHaveCount(0);
      await expect(writing).toBeVisible();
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
      await pane(page).getByRole('button', { name: 'Later', exact: true }).click();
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
      await waiting(page);
      await open(page, 'Alpha plan');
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
      if (!touch) await page.mouse.move(0, 0);
      await ask();
      await expect(answering).toBeVisible();
      await expect(writing).toBeHidden();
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
      await expect(writing).toBeHidden();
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
    await waiting(page);
    await open(page, 'Alpha plan');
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
    await expect(answer, 'an answer never runs on into another question').toHaveValue('');
  } finally { await f.close(); }
});

test('a choice shows the written answer it carries before it is sent', async ({ page }) => {
  const f = await started(page, ['Alpha plan']);
  try {
    const thread = (await f.state()).comments[0].thread;
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Now?', options: ['Later'], respondent: 'commander', affects: [], supersedes: null });
    await waiting(page);
    await open(page, 'Alpha plan');
    const answer = pane(page).getByLabel('Your answer', { exact: true }), later = pane(page).getByRole('button', { name: 'Later', exact: true });
    const state = async () => (await f.state()).questions.find(q => q.thread === thread)?.state;
    await answer.fill('Forgotten words');
    await pane(page).getByRole('button', { name: 'Write a message', exact: true }).click();
    await expect(answer).toHaveCount(0);
    await later.click();
    await expect(answer).toHaveValue('Forgotten words');
    await expect(pane(page).getByText('What you wrote here goes with your choice.')).toBeVisible();
    expect(await state()).toBe('yours');
    await later.click();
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
    await pane(page).getByRole('button', { name: 'Answer the decision', exact: true }).click();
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
    await waiting(page);
    await open(page, 'Alpha plan');
    await page.route('**/api/drafts/**', route => route.fulfill({ status: 500, json: { error: 'No room' } }));
    const field = pane(page).getByLabel('Your answer', { exact: true });
    await field.fill('Still mine');
    await field.press('Control+Shift+Enter');
    await expect(pane(page).getByText('Nothing was sent; your answer is still here.')).toBeVisible();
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
      await waiting(page);
      await open(page, 'Alpha plan');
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
      await later.click();
      await expect(pane(page).locator('[data-decision-composer] .thumb img')).toBeVisible();
      await later.click();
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
      await waiting(page);
      await open(page, 'Alpha plan');
      const held = new Promise<void>(done => { fail = done; });
      await page.route('**/api/images', async route => { await held; await route.fulfill({ status: 500, json: { error: 'Image store is full' } }); });
      await pane(page).getByLabel('Attach images to the answer', { exact: true }).setInputFiles(png);
      await pane(page).getByRole('button', { name: 'Write a message', exact: true }).click();
      fail();
      await expect(pane(page).getByRole('button', { name: 'Answer the decision · needs a look', exact: true })).toBeVisible();
      await pane(page).getByRole('button', { name: 'Later', exact: true }).click();
      await expect(pane(page).locator('[data-decision-composer] [data-notice="question-problem"]')).toBeVisible();
      expect((await f.state()).questions.find(q => q.thread === thread)?.state).toBe('yours');
    } finally { fail(); await page.unrouteAll({ behavior: 'wait' }); await f.close(); }
  });
});

const answerInput = (page: Page) => pane(page).getByLabel('Your answer', { exact: true });
const choice = (page: Page) => pane(page).getByRole('button', { name: 'Ship now', exact: true });
const answerSend = (page: Page) => pane(page).getByRole('button', { name: 'Send answer ↗', exact: true });

async function conversation(page: Page, bodies = ['Alpha plan']) {
  const f = await started(page, bodies);
  const thread = (await f.state()).comments[0].thread;
  await f.enroll();
  const ask = async () => (await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Ship it now?', options: ['Ship now', 'Later'], respondent: 'commander', affects: [], supersedes: null }) as { key: string }).key;
  const said = async () => (await f.state()).comments.filter(c => c.thread === thread && c.actor === 'commander').map(c => c.body);
  const decision = async () => (await f.state()).questions.find(q => q.thread === thread)?.state;
  return { f, thread, ask, said, decision };
}

test.describe('at a desk', () => {
  test.use({ viewport: { width: 1280, height: 800 } });

  for (const held of ['the cursor', 'the pointer']) test(`a decision that arrives leaves the input under ${held} as it was`, async ({ page }) => {
    const { f, ask, said, decision } = await conversation(page);
    try {
      await open(page, 'Alpha plan');
      const send = pane(page).locator('form.composer button.send');
      await message(page).click();
      if (held === 'the pointer') { await message(page).fill('Thanks, reading'); await message(page).blur(); }
      const { x, y, width, height } = (await send.boundingBox())!;
      if (held === 'the pointer') await page.mouse.move(x + width / 2, y + height / 2);
      await ask();
      await expect(choice(page)).toBeVisible();
      await expect(pane(page).getByRole('button', { name: /^Answer the decision/ })).toBeVisible();
      if (held === 'the cursor') { await expect(message(page)).toBeFocused(); await page.keyboard.type('Thanks, reading'); }
      await page.mouse.click(x + width / 2, y + height / 2);
      await expect.poll(said).toEqual(['Alpha plan', 'Thanks, reading']);
      expect(await decision()).toBe('yours');
    } finally { await f.close(); }
  });

  test('a decision closed elsewhere keeps the words being written and never puts Send under the pointer', async ({ page }) => {
    const { f, thread, ask, said, decision } = await conversation(page);
    try {
      await open(page, 'Alpha plan');
      await message(page).fill('A draft not to be sent');
      await message(page).blur();
      await page.mouse.move(0, 0);
      const question = await ask();
      await answerInput(page).fill('Because of cost');
      await answerSend(page).hover();
      const { x, y, width, height } = (await answerSend(page).boundingBox())!;
      const basis = (await f.state()).questions.find(q => q.id === question)!.response_basis;
      await f.apply('commander', { operation: 'answer', thread, question, basis, body: 'Later' });
      await expect(choice(page)).toHaveCount(0);
      await page.mouse.click(x + width / 2, y + height / 2);
      await expect(answerInput(page)).toHaveValue('Because of cost');
      await expect(pane(page).getByText('This decision is no longer open.')).toBeVisible();
      await expect(answerSend(page)).toBeDisabled();
      expect(await said()).toEqual(['Alpha plan', 'Later']);
      await pane(page).getByRole('button', { name: 'Comment', exact: true }).click();
      await expect.poll(said).toEqual(['Alpha plan', 'Later', 'Because of cost']);
      await pane(page).getByRole('heading', { level: 2 }).click();
      await expect(message(page)).toHaveValue('A draft not to be sent');
      await expect(answerInput(page)).toHaveCount(0);
      expect(await decision()).toBe('answered');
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

  test('a comment whose receipt was lost leaves the answer input once its retry is confirmed', async ({ page }) => {
    const { f, ask, said, decision } = await conversation(page);
    try {
      await ask();
      await waiting(page);
      await open(page, 'Alpha plan');
      await answerInput(page).fill('Because of cost');
      await page.route('**/api/commands', async route => { await route.fetch(); await route.abort('connectionreset'); }, { times: 1 });
      await pane(page).getByRole('button', { name: 'Comment', exact: true }).click();
      const retry = pane(page).getByRole('button', { name: 'Retry saved submission', exact: true });
      await expect(answerInput(page)).toHaveValue('Because of cost');
      await retry.click();
      await expect(retry).toHaveCount(0);
      await expect(answerInput(page)).toHaveValue('');
      expect(await said()).toEqual(['Alpha plan', 'Because of cost']);
      expect(await decision()).toBe('yours');
    } finally { await f.closeRouted(page); }
  });

  test('an answer without a receipt is called unconfirmed, not refused, and its retry closes the decision', async ({ page }) => {
    const { f, ask, decision } = await conversation(page);
    try {
      await ask();
      await waiting(page);
      await open(page, 'Alpha plan');
      await answerInput(page).fill('Because of cost');
      await page.route('**/api/commands', route => route.abort('connectionrefused'), { times: 1 });
      await answerSend(page).click();
      await expect(pane(page).getByText('This change is not confirmed saved.')).toBeVisible();
      await expect(pane(page).getByText('The workspace refused it')).toHaveCount(0);
      await expect(answerInput(page)).toHaveValue('Because of cost');
      await pane(page).getByRole('button', { name: 'Retry saved submission', exact: true }).click();
      await expect.poll(decision).toBe('answered');
      await expect(message(page)).toBeVisible();
      await expect(answerInput(page)).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });

  test('Ctrl+Enter in the answer input writes the words down and sends nothing', async ({ page }) => {
    const { f, ask, said, decision } = await conversation(page);
    try {
      await ask();
      await waiting(page);
      await open(page, 'Alpha plan');
      await answerInput(page).fill('Because of cost');
      await answerInput(page).press('Control+Enter');
      await expect(kept(page).filter({ hasText: 'Because of cost' })).toBeVisible();
      await expect(message(page)).toBeFocused();
      expect(await said()).toEqual(['Alpha plan']);
      expect(await decision()).toBe('yours');
      await pane(page).getByRole('button', { name: 'Answer the decision', exact: true }).click();
      await expect(answerInput(page)).toHaveValue('');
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
      await waiting(page);
      await open(page, 'Alpha plan');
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
