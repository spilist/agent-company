import { test, expect, type Locator, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { Fixture } from './workspace-fixture.ts';
import { kept, message, onScreen, open, pane, send, shot, sizes, started } from './comment-fixture.ts';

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
