import { test, expect, type Locator, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { message, open, pane, send, shot, started } from './comment-fixture.ts';

for (const [name, width, height] of [['phone', 390, 844], ['desktop', 1280, 800]] as const) {
  test(`${name}: sending and message options`, async ({ page }, info) => {
    await page.setViewportSize({ width, height });
    const f = await started(page, ['First message', 'Another message']);
    const gate = Promise.withResolvers<void>(), held = Promise.withResolvers<void>();
    try {
      await open(page, 'First message');
      const conversation = pane(page).getByRole('region', { name: 'Conversation' });
      const first = conversation.getByRole('article').first();
      await expect(conversation.getByText('Source & receipt')).toBeHidden();
      await first.getByLabel('Message options').click();
      await expect(first.getByText('Source & receipt')).toBeVisible();
      await expect(first.getByText('Original human message')).toBeVisible();
      await shot(page, info, `${name}-message-options`);
      await first.getByLabel('Message options').click();
      await expect(conversation.getByText('Source & receipt')).toBeHidden();
      await message(page).fill('A message to send');
      await page.route('**/api/commands', async route => { held.resolve(); await gate.promise; await route.continue(); }, { times: 1 });
      const geometry = async () => Promise.all([pane(page), message(page), send(page)].map(part => part.boundingBox()));
      const before = await geometry(), near = (n: number) => ({ asymmetricMatch: (is: number) => Math.abs(is - n) < 0.5 });
      const stable = async () => expect(await geometry()).toEqual(before.map(box => ({ x: near(box!.x), y: near(box!.y), width: near(box!.width), height: near(box!.height) })));
      await send(page).click();
      await held.promise;
      await page.waitForTimeout(800);
      await stable();
      await shot(page, info, `${name}-sending`);
      gate.resolve();
      await expect(conversation.getByText('A message to send', { exact: true })).toBeVisible();
      await page.waitForTimeout(1000);
      await stable();
    } finally { gate.resolve(); await f.close(); }
  });
}

const button = (page: Page, name: string | RegExp) => page.getByRole('button', { name, exact: true }).or(page.getByRole('link', { name, exact: true })).filter({ visible: true }).first();
const touching = async (page: Page) => { const cdp = await page.context().newCDPSession(page); return (type: 'touchStart' | 'touchMove' | 'touchEnd', ...touchPoints: { x: number; y: number }[]) => cdp.send('Input.dispatchTouchEvent', { type, touchPoints }); };
const middle = async (target: Locator, up = 0) => { const box = (await target.boundingBox())!; return { x: box.x + box.width / 2, y: box.y + box.height / 2 - up }; };
const write = (page: Page) => message(page).fill('Words');
/** A screen, the way there, a control on it and the answer that comes while a finger is on that control. */
const screens: [string, string, (page: Page) => Promise<unknown>, (page: Page) => Locator, ('fails' | 'images' | 'push')?][] = [
  ['home', '', async () => {}, page => button(page, /^(Read grounds|Open decision)/)],
  ['recent', '', page => button(page, 'Recent').click(), page => page.locator('.recent-view').getByRole('link').or(page.locator('.recent-view').getByRole('button')).first()],
  ['a conversation', 'other/THREAD', write, page => button(page, 'Close conversation')],
  ['the row of unsent words', 'other/THREAD', async () => {}, page => button(page, /^2 unsent drafts/)],
  ['its list', 'other/THREAD', page => button(page, /^2 unsent drafts/).click(), page => pane(page).getByRole('list', { name: 'Unsent words' }).getByRole('button').first()],
  ['a choice', 'other/THREAD', async () => {}, page => pane(page).locator('.options button').last()],
  ['Write as a picture arrives', 'other/THREAD', async page => { await write(page); await pane(page).locator('input[type=file]').first().setInputFiles({ name: 'a.png', mimeType: 'image/png', buffer: await page.screenshot() }); }, page => pane(page).getByRole('button', { name: 'Write', exact: true }), 'images'],
  ['settings', 'other', page => button(page, 'Settings').click(), page => button(page, /^Colour mode/), 'push'],
  ['a repository', 'ac', async () => {}, page => button(page, 'Files'), 'fails'],
  ['Send as the read fails', 'other/THREAD', write, send, 'fails'],
];
for (const width of [390, 1280]) test(`${width} px: what the server answers waits for the finger, whose press counts, on every screen`, async ({ browser }) => {
  test.setTimeout(120000);
  const f = new Fixture(), context = await browser.newContext({ viewport: { width, height: 800 }, hasTouch: true, isMobile: width === 390 });
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Plan today', session: 'fixture-codex' })).result.thread as string;
    await f.enroll();
    const news = async () => f.apply('fixture-codex', { operation: 'comment', thread, body: 'News. '.repeat(90) }).then(async () => f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'What happened and what remains. '.repeat(40), options: ['Keep it', 'Drop it'], respondent: 'commander', affects: [], supersedes: null }));
    const unsent: Record<string, string> = {};
    for (let i = 0; i < 2; i++) {
      const { key } = await news();
      await f.apply('commander', { operation: 'answer', thread, question: key, basis: (await f.state()).questions.find(q => q.id === key)!.response_basis, body: 'Drop it' });
      unsent[`ac.answer.${key}`] = 'Never sent';
    }
    await news();
    for (const [name, path, prepare, target, how] of screens) await test.step(name, async () => {
      const page = await context.newPage(), finger = await touching(page), gate = Promise.withResolvers<void>(), asked = Promise.withResolvers<void>();
      const hold = () => page.route(how === 'images' || how === 'push' ? `**/api/${how}/**` : '**/api/state*', async route => { asked.resolve(); await gate.promise; await (how === 'fails' ? route.fulfill({ status: 500, body: '{}' }) : route.continue()); });
      const look = () => page.evaluate(() => JSON.stringify([document.body.innerText, ...[...document.querySelectorAll('button, a[href], input, textarea, summary, img')].map(e => [(e as HTMLButtonElement).disabled, e.getBoundingClientRect()])]).replace(/\\d+[smh] ago/g, ''));
      await f.openAuthenticated(page, `/agent-company/${path.replace('THREAD', thread)}`, unsent);
      page.setDefaultTimeout(8000);
      if (how === 'images' || how === 'push') await hold();
      await prepare(page);
      await target(page).evaluate(e => e.scrollIntoView({ block: 'center' }));
      if (!how || how === 'fails') { await hold(); if (!how) await news(); await page.evaluate(() => dispatchEvent(new Event('online'))); }
      await asked.promise;
      await page.waitForTimeout(700); // A choice counts only once it has stood still.
      await target(page).evaluate(e => { e.addEventListener('click', () => { Object.assign(window, { pressed: true }); }); addEventListener('pointerdown', ({ pointerId }) => { Object.assign(window, { finger: pointerId }); }, { capture: true, once: true }); });
      await finger('touchStart', await middle(target(page)));
      const before = await look();
      await page.evaluate(() => { for (const type of ['pointerdown', 'pointerup']) dispatchEvent(new PointerEvent(type, { pointerId: 900 })); dispatchEvent(new PointerEvent('pointermove', { pointerId: 901, pointerType: 'mouse', isPrimary: true })); }); // A second finger comes and goes.
      gate.resolve();
      await page.waitForTimeout(550);
      await page.evaluate(() => { for (const type of ['pointerup', 'pointerdown']) dispatchEvent(new PointerEvent(type, { pointerId: (window as unknown as { finger: number }).finger, isPrimary: true })); });
      await page.waitForTimeout(550);
      expect(await look(), 'a press again at once holds what the first one held').toBe(before);
      await finger('touchEnd');
      await page.waitForFunction(() => 'pressed' in window);
      await expect.poll(look).not.toBe(before);
      await page.unrouteAll({ behavior: 'wait' });
      await page.waitForFunction(() => !Object.keys(localStorage).some(key => key.startsWith('ac.pending'))); // What the press wrote has its receipt.
    });
  } finally { await context.close(); await f.close(); }
});

test('a finger that stays lets the page go on, one that slides off Send sends nothing, and words stay when the post fails', async ({ browser }) => {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true }), page = await context.newPage(), f = await started(page, ['Plan today']);
  try {
    await open(page, 'Plan today');
    await write(page); await message(page).blur();
    const finger = await touching(page), said = async () => (await f.state()).comments.filter(c => c.body === 'Words').length;
    await finger('touchStart', await middle(send(page)));
    await f.apply('commander', { operation: 'comment', thread: (await f.state()).threads[0]!.id, body: 'News' });
    await expect(pane(page).getByText('News', { exact: true })).toBeVisible();
    await page.route('**/_app/version.json', route => route.fulfill({ json: { version: 'a'.repeat(40) } }));
    await Promise.all([page.waitForResponse('**/_app/version.json'), page.evaluate(() => { Object.assign(window, { stayed: true }); dispatchEvent(new Event('online')); })]);
    await page.waitForTimeout(400);
    expect(await page.evaluate(() => 'stayed' in window), 'a new version waits for the finger').toBe(true);
    for (const up of [20, 60, 120]) await finger('touchMove', await middle(send(page), up));
    await finger('touchEnd');
    await page.waitForFunction(() => !('stayed' in window)); // It reloads once the finger lifts.
    await expect(message(page)).toHaveValue('Words');
    await page.route('**/api/commands', route => route.abort());
    await send(page).tap();
    const retry = page.getByRole('button', { name: 'Retry saved submission', exact: true }).first();
    await expect(retry).toBeVisible();
    await expect(pane(page).getByText('Words', { exact: true })).toBeVisible();
    expect(await said()).toBe(0);
    await page.unrouteAll({ behavior: 'wait' });
    await retry.click();
    await expect.poll(said).toBe(1);
  } finally { await context.close(); await f.close(); }
});
