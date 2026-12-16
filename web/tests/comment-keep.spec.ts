import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { kept, message, open, pane, send, shot, started } from './comment-fixture.ts';

test.use({ viewport: { width: 390, height: 664 }, hasTouch: true });
const arriving = (page: Page) => pane(page).getByRole('group', { name: 'Message being written', exact: true });
const said = (page: Page) => pane(page).getByRole('form', { name: 'Message composer', exact: true }).getByRole('status');
const write = (page: Page) => pane(page).getByRole('button', { name: 'Write', exact: true });
/** Holds every draft request until `answer` is called with what the workspace is to say: nothing for its own answer. */
async function held(page: Page) {
  let let_go: (refusal?: string) => void = () => {};
  const gate = () => new Promise<string | undefined>(done => { let_go = done; });
  let waiting = gate(); let asked = 0;
  await page.route('**/api/drafts/**', async route => { asked++; const refusal = await waiting; waiting = gate(); return refusal ? route.fulfill({ status: 503, json: { error: refusal } }) : route.continue(); });
  return { answer: (refusal?: string) => let_go(refusal), asked: () => asked };
}

test('a slow write shows its text as being written at once, keeps what is typed meanwhile apart, and writes nothing twice', async ({ page }, info) => {
  const f = await started(page);
  try {
    const drafts = await held(page);
    await open(page, 'Alpha plan');
    await message(page).fill('Slow to keep');
    await write(page).click();
    await expect(arriving(page)).toContainText('Writing…');
    await expect(arriving(page)).toContainText('Slow to keep');
    await expect(message(page), 'the text left the input at once').toHaveValue('');
    await expect(send(page), 'what is being written counts as something to send').toHaveAccessibleDescription(/Send 1/);
    await message(page).fill('More typed meanwhile');
    await expect.poll(drafts.asked).toBe(1);
    await shot(page, info, 'p664-slow-write-pending');
    expect(f.show().drafts).toEqual([]);
    drafts.answer();
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toContainText('Slow to keep');
    await expect(arriving(page)).toHaveCount(0);
    await expect(message(page)).toHaveValue('More typed meanwhile');
    await shot(page, info, 'p664-slow-write-landed');
    await write(page).click();
    await expect(arriving(page)).toContainText('More typed meanwhile');
    drafts.answer();
    await expect(kept(page)).toHaveCount(2);
    expect(f.show().drafts!.map(d => d.command.body), 'each text is written once').toEqual(['Slow to keep', 'More typed meanwhile']);

    await message(page).fill('Asked and never answered');
    await write(page).click();
    await expect(arriving(page)).toBeVisible();
    const alpha = f.show().comments.find(c => c.body === 'Alpha plan')!.thread; const beta = f.show().comments.find(c => c.body === 'Beta plan')!.thread;
    expect(await page.evaluate(key => JSON.parse(localStorage.getItem(key)!).keeping.body, `ac.compose.thread.${alpha}`), 'the browser remembers a text whose answer has not come').toBe('Asked and never answered');
    await f.keep('commander', 'landed', 0, { operation: 'comment', thread: beta, body: 'Kept before the page closed' });
    await page.evaluate(key => localStorage.setItem(key, JSON.stringify({ body: '', images: [], keeping: { id: 'landed', body: 'Kept before the page closed', images: [] } })), `ac.compose.thread.${beta}`);
    await page.goto(`${f.origin}/agent-company/main/${beta}`);
    await expect(kept(page)).toContainText('Kept before the page closed');
    await expect(message(page), 'a text the workspace kept does not return to its input').toHaveValue('');
    await page.evaluate(key => localStorage.setItem(key, JSON.stringify({ body: 'typed after', images: [], keeping: { id: 'never-kept', body: 'Asked and never answered', images: [] } })), `ac.compose.thread.${alpha}`);
    await page.goto(`${f.origin}/agent-company/main/${alpha}`);
    await expect(kept(page)).toHaveCount(2);
    await expect(message(page), 'one it never kept does, before what was typed since').toHaveValue('Asked and never answered\ntyped after');
    await page.unroute('**/api/drafts/**');
    await pane(page).getByRole('button', { name: 'Close conversation', exact: true }).click();
    await open(page, 'Beta plan');
    await pane(page).getByRole('button', { name: 'Close conversation', exact: true }).click();
    await open(page, 'Alpha plan');
    await expect(message(page)).toHaveValue('Asked and never answered\ntyped after');
    await message(page).press('Control+End');
    await message(page).pressSequentially(' edited');
    await send(page).click();
    await expect.poll(() => f.show().comments.filter(c => c.body === 'Asked and never answered\ntyped after edited').map(c => c.thread)).toEqual([alpha]);
  } finally { await f.close(); }
});

test('a write whose answer comes after the page has read it from the workspace shows once', async ({ page }) => {
  const f = await started(page);
  try {
    let answer = () => {};
    const answered = new Promise<void>(done => { answer = done; });
    await page.route('**/api/drafts/**', async route => { const response = await route.fetch(); await answered; return route.fulfill({ response }); });
    await open(page, 'Alpha plan');
    await message(page).fill('Kept before its answer');
    await write(page).click();
    await expect(kept(page), 'the page reads it from the workspace').toHaveCount(1);
    await expect(arriving(page), 'and no longer shows it as being written').toHaveCount(0);
    answer();
    await expect(send(page)).toHaveAccessibleDescription(/Send 1/);
    await page.waitForTimeout(300);
    await expect(kept(page)).toHaveCount(1);
    await expect(kept(page)).toContainText('Kept before its answer');
  } finally { await f.close(); }
});

test('a refused write is said at the input in words, and the text returns to the input before what was typed since', async ({ page }, info) => {
  const f = await started(page);
  try {
    const drafts = await held(page);
    await open(page, 'Alpha plan');
    await message(page).fill('Refused text');
    await write(page).click();
    await expect(arriving(page)).toContainText('Refused text');
    await message(page).fill('typed since');
    drafts.answer('The store is busy.');
    await expect(said(page)).toHaveText('The written message was not kept; it is still in its input. The store is busy.');
    await expect(message(page)).toHaveValue('Refused text\ntyped since');
    await expect(arriving(page)).toHaveCount(0);
    await expect(kept(page)).toHaveCount(0);
    const notice = (await said(page).boundingBox())!; const input = (await message(page).boundingBox())!;
    expect(Math.abs(notice.y - (input.y + input.height)), 'the refusal is beside the input, not under the top bar').toBeLessThan(120);
    await expect(page.locator('.top').getByRole('status'), 'and is said once').toHaveCount(0);
    await shot(page, info, 'p664-refused-write-at-input');
    expect(f.show().drafts).toEqual([]);
    await write(page).click();
    drafts.answer();
    await expect(kept(page)).toContainText('Refused text\ntyped since');
    await expect(said(page)).toHaveCount(0);
  } finally { await f.close(); }
});

test('sending stops and says so when an open edit cannot be saved', async ({ page }) => {
  const f = await started(page);
  try {
    const posted = f.show().comments.length;
    const thread = f.show().comments.find(c => c.body === 'Alpha plan')!.thread;
    await f.keep('commander', 'held', 0, { operation: 'comment', thread, body: 'Held as written' });
    await open(page, 'Alpha plan');
    await kept(page).getByRole('button', { name: 'Edit', exact: true }).click();
    const revision = pane(page).getByRole('textbox', { name: 'Edit written message', exact: true });
    await revision.fill('Edited and never saved');
    const commands: unknown[] = [];
    page.on('request', request => { if (request.url().endsWith('/api/commands')) commands.push(request.postDataJSON()); });
    await page.route('**/api/drafts/**', route => route.fulfill({ status: 503, json: { error: 'The store is busy.' } }));
    await send(page).click();
    await expect(said(page)).toHaveText('Nothing was sent: this edit could not be saved. The store is busy.');
    await expect(revision, 'the edit stays open with its text').toHaveValue('Edited and never saved');
    await page.waitForTimeout(500);
    expect(commands, 'nothing left').toEqual([]);
    expect(f.show().comments.length).toBe(posted);
    expect(f.show().drafts!.map(d => d.command.body)).toEqual(['Held as written']);
    await page.unroute('**/api/drafts/**');
    await send(page).click();
    await expect.poll(() => f.show().comments.at(-1)!.body).toBe('Edited and never saved');
    await expect(said(page)).toHaveCount(0);
  } finally { await f.close(); }
});

test('on a phone the link to the terminal is a 44px touch target that moves nothing around it', async ({ page }, info) => {
  const f = new Fixture();
  try {
    await f.start(); await f.connect(page);
    const thread = await f.say(page);
    const owner = pane(page).locator('.owner');
    const full = (await owner.boundingBox())!;
    const link = pane(page).getByRole('link', { name: 'Open the terminal', exact: true });
    // Enabling the quota rail changes the pane width. Observe that change separately from the terminal arriving.
    let linked = false;
    await page.route('**/api/state*', async route => {
      const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
      const panes = linked ? { [thread]: { host: 'fixture', pane: '%1' } } : {};
      await route.fulfill({ response, json: { ...await response.json(), overlord: 'https://overlord.test', panes } });
    });
    const tokens = page.getByRole('button', { name: 'Tokens', exact: true });
    await expect(tokens).toBeVisible();
    await expect(link).toHaveCount(0);
    const before = (await owner.boundingBox())!;
    const rail = (await tokens.boundingBox())!;
    expect(before.x).toBeGreaterThanOrEqual(rail.x + rail.width);
    expect(before.x + before.width).toBe(full.x + full.width);
    expect([before.y, before.height]).toEqual([full.y, full.height]);
    const views = (await pane(page).getByRole('navigation', { name: 'Conversation views', exact: true }).boundingBox())!;
    linked = true;
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await expect(link).toBeVisible();
    await expect(pane(page).getByRole('button', { name: 'Open terminal' })).toHaveCount(0);
    await expect(owner).not.toContainText('tmux pane');
    const target = (await link.boundingBox())!;
    expect(Math.min(target.width, target.height)).toBeGreaterThanOrEqual(44);
    expect(target.y + target.height, 'it does not reach into the view buttons').toBeLessThanOrEqual(views.y);
    expect((await owner.boundingBox())!, 'its line stays where it was').toEqual(before);
    expect(await link.evaluate(el => document.elementFromPoint(el.getBoundingClientRect().x + 20, el.getBoundingClientRect().y + 4) === el), 'the top of the target reaches the link').toBe(true);
    await shot(page, info, 'p664-terminal-link');
  } finally { await f.close(); }
});
