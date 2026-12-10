import { test, expect, type Locator } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { kept, message, onScreen, open, pane, send, shot, sizes, started } from './comment-fixture.ts';

const png = { name: 'observation.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') };
const box = async (target: Locator) => (await target.boundingBox())!;

for (const [name, width, height, touch] of sizes) test.describe(name, () => {
  test.use({ viewport: { width, height }, hasTouch: touch });

  test('the input sits at the bottom of its conversation, a board has only its new post-it input, and each opens ready to use', async ({ page }, info) => {
    const f = await started(page);
    try {
      await expect(page.locator('.composer-dock')).toHaveCount(0);
      await expect(page.getByRole('textbox', { name: 'New post-it', exact: true })).toHaveCount(0);
      const board = page.getByRole('region', { name: 'Everything else whiteboard', exact: true });
      const fresh = await f.fresh(page);
      expect(await board.evaluate((b, form) => b.contains(form), await fresh.elementHandle())).toBe(true);
      const note = fresh.getByRole('textbox', { name: 'New post-it', exact: true });
      if (!touch) await expect(note).toBeFocused();
      else { await note.tap(); await expect(fresh.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible(); await fresh.getByRole('button', { name: 'Toggle virtual keyboard' }).tap(); }
      expect((await box(note)).width, 'the input has the width of its board').toBeGreaterThanOrEqual((await box(board)).width - 40);
      await page.getByRole('button', { name: 'New post-it on Everything else', exact: true }).click();
      await expect(fresh).toBeHidden();
      await f.fresh(page);
      await note.fill('Held on the board');
      await fresh.getByRole('button', { name: 'Write', exact: true }).click();
      await expect(fresh.getByRole('group', { name: 'Written message', exact: true })).toBeVisible();
      await page.getByRole('button', { name: 'Whiteboards', exact: true }).focus();
      await page.getByRole('button', { name: 'New post-it on Everything else', exact: true }).click();
      await expect(fresh, 'a board that holds something written keeps its input').toBeVisible();
      if (!touch) await expect(note, 'and the button leads to it').toBeFocused();

      await open(page, 'Alpha plan');
      const form = pane(page).getByRole('form', { name: 'Message composer', exact: true });
      await expect(message(page)).toBeVisible();
      await expect(page.getByRole('textbox', { name: 'Message', exact: true })).toHaveCount(1);
      // A keyboard device is ready to type; a touch screen keeps its keyboard down until the input is touched.
      await expect(touch ? pane(page).getByRole('heading', { level: 2 }) : message(page)).toBeFocused();
      if (touch) { await message(page).tap(); await expect(form.getByRole('group', { name: 'Virtual keyboard' })).toBeVisible(); await form.getByRole('button', { name: 'Toggle virtual keyboard' }).tap(); }
      await expect.poll(async () => {
        const p = await box(pane(page)); const c = await box(form); const b = await box(pane(page).locator('.pane-body'));
        return Math.abs(p.y + p.height - (c.y + c.height)) <= 1 && b.y + b.height <= c.y + 1 && p.y + p.height <= height && c.width <= p.width;
      }).toBe(true);
      expect((await box(message(page))).width, 'the input has the width of the conversation').toBeGreaterThan(Math.min(width, 520) - 30);
      for (const view of ['Knowledge', 'Conversation']) { await pane(page).getByRole('button', { name: view, exact: true }).click(); await expect(form).toBeVisible(); }
      await page.screenshot({ path: info.outputPath(`conversation-${name}.png`) });
    } finally { await f.close(); }
  });

  test('a long written message and a raised keyboard leave the input and send in view, and a sent message is scrolled into view', async ({ page }, info) => {
    test.setTimeout(60000);
    const f = await started(page, ['Alpha plan']);
    try {
      const thread = f.show().comments[0].thread;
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
      const original = f.show().comments.find(c => c.body === 'Alpha plan')!;
      await f.apply('commander', { operation: 'amend', thread: original.thread, comment: original.id, body: 'Alpha plan, amended' });
      await page.reload();
      await open(page, 'Alpha plan, amended');
      const sized: [string, Locator][] = [['New post-it', page.getByRole('button', { name: 'New post-it on Everything else', exact: true })], ['Close', page.getByRole('button', { name: 'Close conversation', exact: true })]];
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
      expect(f.show().drafts![0].command.images).toHaveLength(1);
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
      expect(f.show().drafts).toEqual([]);
      const undo = button('Undo delete'); const u = await box(undo);
      if (touch) expect(Math.min(u.width, u.height), 'Undo delete').toBeGreaterThanOrEqual(44);
      await undo.click();
      await expect(kept(page)).toContainText('With a picture');
      await expect(kept(page).locator('img')).toBeVisible();
      expect(f.show().drafts!.map(d => [d.command.body, d.command.images?.length])).toEqual([['With a picture', 1]]);
    } finally { await f.close(); }
  });
});

test('an empty board shows its open input or none, and the button toggles it', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    await f.zoom(page);
    const add = page.getByRole('button', { name: 'New post-it on Everything else', exact: true });
    await expect(page.getByRole('textbox', { name: 'New post-it', exact: true })).toHaveCount(0);
    await add.click();
    await expect(page.getByRole('textbox', { name: 'New post-it', exact: true })).toBeFocused();
    await add.click();
    await expect(page.getByRole('textbox', { name: 'New post-it', exact: true })).toHaveCount(0);
  } finally { await f.close(); }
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
