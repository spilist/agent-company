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
    expect((await f.state()).drafts).toEqual([]);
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
    expect((await f.state()).drafts!.map(d => d.command.body), 'each text is written once').toEqual(['Slow to keep', 'More typed meanwhile']);

    await message(page).fill('Asked and never answered');
    await write(page).click();
    await expect(arriving(page)).toBeVisible();
    const alpha = (await f.state()).comments.find(c => c.body === 'Alpha plan')!.thread; const beta = (await f.state()).comments.find(c => c.body === 'Beta plan')!.thread;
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
    await expect.poll(async () => (await f.state()).comments.filter(c => c.body === 'Asked and never answered\ntyped after edited').map(c => c.thread)).toEqual([alpha]);
  } finally { await f.close(); }
});

test('a write whose answer comes after the page has read it from the workspace shows once', async ({ page }) => {
  const f = await started(page);
  try {
    const { promise: answered, resolve: answer } = Promise.withResolvers<void>();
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

test('a refused write is said at the input in words, and the text returns to the input before what was typed since; one kept without an answer stays one', async ({ page }, info) => {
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
    expect((await f.state()).drafts).toEqual([]);
    await write(page).click();
    drafts.answer();
    await expect(kept(page)).toContainText('Refused text\ntyped since');
    await expect(said(page)).toHaveCount(0);
    await page.route('**/api/drafts/**', async route => { await route.fetch(); await route.abort(); }, { times: 1 });
    await message(page).fill('Once');
    await write(page).click();
    await expect(kept(page)).toHaveCount(2);
    await expect(message(page)).toHaveValue('Once');
    await write(page).click();
    await expect(message(page)).toHaveValue('');
    await message(page).fill('Next');
    await write(page).click(); drafts.answer(); // It lets go every write that was asked.
    await expect(kept(page).filter({ hasText: 'Next' })).toHaveCount(1);
    expect((await f.state()).drafts!.map(draft => draft.command.body)).toEqual(['Refused text\ntyped since', 'Once', 'Next']);
  } finally { await f.close(); }
});

test('sending stops and says so when an open edit cannot be saved', async ({ page }) => {
  const f = await started(page);
  try {
    const posted = (await f.state()).comments.length;
    const thread = (await f.state()).comments.find(c => c.body === 'Alpha plan')!.thread;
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
    expect((await f.state()).comments.length).toBe(posted);
    expect((await f.state()).drafts!.map(d => d.command.body)).toEqual(['Held as written']);
    await page.unroute('**/api/drafts/**');
    await send(page).click();
    await expect.poll(async () => (await f.state()).comments.at(-1)!.body).toBe('Edited and never saved');
    await expect(said(page)).toHaveCount(0);
  } finally { await f.close(); }
});

test('on a phone the link to the terminal is a 44px touch target that moves nothing around it', async ({ page }, info) => {
  const f = new Fixture();
  try {
    const opened: string[] = [];
    await page.route('**/api/terminal-open', route => {
      opened.push(route.request().url());
      return route.fulfill({ status: 500 });
    });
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
    await expect(page.getByRole('button', { name: 'Terminals', exact: true })).toBeVisible();
    await expect(tokens).toBeVisible();
    await expect(link).toHaveCount(0);
    await expect(pane(page).getByRole('button', { name: 'Open terminal' })).toHaveCount(0);
    const before = (await owner.boundingBox())!;
    const rail = (await tokens.boundingBox())!;
    expect(before.x).toBeGreaterThanOrEqual(rail.x + rail.width);
    expect(before.x + before.width).toBe(full.x + full.width);
    expect([before.y, before.height]).toEqual([full.y, full.height]);
    const views = (await pane(page).getByRole('navigation', { name: 'Conversation views', exact: true }).boundingBox())!;
    linked = true;
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await expect(link).toHaveAttribute('href', /\/t\/fixture\/1/);
    expect(opened).toEqual([]);
    const target = (await link.boundingBox())!;
    expect(Math.min(target.width, target.height)).toBeGreaterThanOrEqual(44);
    expect(target.y + target.height, 'it does not reach into the view buttons').toBeLessThanOrEqual(views.y);
    expect((await owner.boundingBox())!, 'its line stays where it was').toEqual(before);
    expect(await link.evaluate(el => document.elementFromPoint(el.getBoundingClientRect().x + 20, el.getBoundingClientRect().y + 4) === el), 'the top of the target reaches the link').toBe(true);
    await shot(page, info, 'p664-terminal-link');
  } finally { await f.closeRouted(page); }
});

const png = { name: 'photo.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aOMsAAAAASUVORK5CYII=', 'base64') };


test('a short disconnect is quiet while long failure, uncertain input and login need the visible notice', async ({ page }) => {
  test.setTimeout(60000);
  await page.clock.install();
  const f = new Fixture();
  try {
    await f.start();
    await f.connect(page);
    let offline = false;
    await page.route('**/api/state', route => offline ? route.abort('failed') : route.continue());
    offline = true;
    await page.clock.runFor(3000);
    await page.clock.runFor(3000);
    await expect(page.getByText(/Last updated \d+s ago · reconnecting…/)).toBeVisible();
    await expect(page.getByText('Disconnected · showing last observation')).toHaveCount(0);
    await page.evaluate(() => new MutationObserver(() => { if (document.body.textContent?.includes('Disconnected')) document.body.dataset.flashed = 'yes'; }).observe(document.body, { subtree: true, childList: true, characterData: true }));
    await page.clock.runFor(9000);
    await expect(page.getByText('Disconnected · showing last observation')).toBeVisible();
    expect(await page.locator('body').getAttribute('data-flashed')).toBe('yes');
    offline = false;
    await page.clock.runFor(3000);
    await expect(page.getByText('Disconnected · showing last observation')).toHaveCount(0);
    // An uncertain saved submission is always shown with Retry.
    await page.route('**/api/commands', route => route.abort('failed'), { times: 1 });
    const form = page.getByRole('form', { name: 'New request composer', exact: true });
    await form.getByRole('textbox', { name: 'New request', exact: true }).fill('Unconfirmed input');
    await form.getByRole('button', { name: /^Send/, exact: false }).click();
    const retry = page.getByRole('button', { name: 'Retry saved submission', exact: true });
    await expect(retry).toBeVisible();
    await expect(page.getByText(/no confirmed receipt/)).toBeVisible();
    // Login need is a visible prompt, not hidden behind a quiet stale line.
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Connect to the workspace' })).toBeVisible();
    await expect(page.getByLabel('Access key', { exact: true })).toBeVisible();
  } finally { await f.close(); }
});

test('image upload progress is readable on a phone while the file is being preserved', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Attach an image here', session: 'fixture-codex' })).result.thread as string;
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    await page.goto(`${f.origin}/agent-company/other/${thread}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    let release!: () => void;
    const held = new Promise<void>(done => release = done);
    await page.route('**/api/images', async route => { await held; await route.continue(); });
    await pane.getByLabel('Attach images', { exact: true }).setInputFiles(png);
    await expect(pane.getByRole('status').filter({ hasText: 'Uploading image 1 of 1…' })).toBeVisible();
    release();
    await expect(pane.locator('.thumb img')).toBeVisible();
    await expect(pane.getByRole('status').filter({ hasText: 'Uploading image' })).toHaveCount(0);
  } finally { await f.closeRouted(page); }
});

test('a phone conversation uses the full width and flattens nested boxes instead of cutting prose width', async ({ page, browser }) => {
  const f = new Fixture();
  try {
    await f.start();
    const body = 'Commander asks for a clear answer about how the recent view should show threads and the work in progress. '.repeat(4);
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' })).result.thread as string;
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'A detailed agent reply explains the current board status and the next steps. '.repeat(6) });
    await f.enroll();
    const longPath = `/example/${'folder/'.repeat(10)}log.txt`;
    const longHash = 'a'.repeat(64);
    const grounds = `1. First evidence line with a long address https://example.test/a/very/long/path/that/keeps/wrapping

> 9. Quoted evidence
> 10. Second item
>     - ${longPath}
>
> > 1. Hash ${longHash}`;
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Which path should we take now?', options: ['A', 'B'], respondent: 'commander', affects: [], supersedes: null, grounds });
    await page.route('**/api/state', async route => {
      const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
      const state = await response.json();
      await route.fulfill({ response, json: { ...state, overlord: f.origin, panes: {} }, headers: { ...response.headers(), etag: '' } });
    });
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    await page.goto(`${f.origin}/agent-company/other/${thread}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await expect(pane).toBeVisible();
    await pane.getByRole('button', { name: 'Read grounds large' }).click();
    const measured = await page.evaluate(() => {
      const width = innerWidth;
      const box = (selector: string) => {
        const el = document.querySelector(selector) as HTMLElement | null;
        if (!el) return null;
        const r = el.getBoundingClientRect();
        const cs = getComputedStyle(el);
        return { width: r.width, pct: r.width / width * 100, paddingLeft: cs.paddingLeft, paddingRight: cs.paddingRight, borderRight: cs.borderRightWidth, borderLeft: cs.borderLeftWidth, background: cs.backgroundColor };
      };
      return {
        width,
        pane: box('.pane'),
        side: box('.side'),
        prose: box('.pane-body .prose'),
        question: box('.pane-body .question'),
        grounds: box('.pane-body .grounds'),
        item: box('.pane-body .grounds-html li'),
      };
    });
    expect(measured.pane!.width).toBeGreaterThanOrEqual(390 - 46);
    expect(measured.prose!.pct, 'conversation prose keeps most of the phone width').toBeGreaterThanOrEqual(80);
    expect(measured.question!.borderRight, 'nested question card has only one side strip').toBe('0px');
    expect(measured.question!.paddingRight).toBe('0px');
    expect(measured.grounds!.borderLeft).toBe('0px');
    expect(measured.grounds!.paddingLeft).toBe('0px');
    expect(measured.grounds!.background).toBe('rgba(0, 0, 0, 0)');
    expect(measured.item!.pct, 'numbered evidence lines are not indented by stacked boxes').toBeGreaterThanOrEqual(75);
    const measure = async (target: Page, width: number) => {
      await target.setViewportSize({ width, height: 844 });
      const html = target.locator('.grounds-html');
      await expect(html).toBeVisible();
      const ordinary = html.locator(':scope > ol > li');
      await expect(ordinary).toBeVisible();
      const ordinaryWidth = await ordinary.evaluate(el => el.clientWidth);
      expect(ordinaryWidth, 'ordinary list keeps a real line width').toBeGreaterThan(width * 0.5);
      const info = await html.evaluate((root, expected) => {
        const quotes = [...root.querySelectorAll('blockquote')];
        const items = [...root.querySelectorAll<HTMLElement>('blockquote li')];
        const visibleColor = (color: string) => color !== 'transparent' && !/^rgba\([^)]*,\s*0(?:\.0+)?\)$/.test(color) && !/\/\s*0(?:\.0+)?%?\s*\)$/.test(color);
        const styles = quotes.map(quote => {
          const style = getComputedStyle(quote);
          return { border: parseFloat(style.borderInlineStartWidth), borderStyle: style.borderInlineStartStyle, visible: visibleColor(style.borderInlineStartColor), opacity: style.opacity, visibility: style.visibility, padding: parseFloat(style.paddingInlineStart), margin: parseFloat(style.marginInlineStart) };
        });
        const probe = document.createElement('span');
        const font = getComputedStyle(items[0]);
        probe.style.cssText = `position:absolute;visibility:hidden;white-space:pre;font-size:${font.fontSize};font-family:${font.fontFamily};font-weight:${font.fontWeight}`;
        probe.textContent = '10. ';
        document.body.append(probe);
        const markerWidth = probe.getBoundingClientRect().width;
        probe.remove();
        const leaf = (needle: string) => items.find(item => item.children.length === 0 && (item.textContent ?? '').includes(needle))!;
        const leafInfo = (el: HTMLElement) => {
          const range = document.createRange(); range.selectNodeContents(el);
          const rects = [...range.getClientRects()].filter(rect => rect.width > 0 && rect.height > 0);
          const box = el.getBoundingClientRect(); const rootBox = root.getBoundingClientRect();
          const clipped = rects.some(rect => rect.left < rootBox.left - 1 || rect.right > rootBox.right + 1 || rect.top < box.top - 1 || rect.bottom > box.bottom + 1) || el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1;
          return { lines: new Set(rects.map(rect => Math.round(rect.top))).size, text: (el.textContent ?? '').trim(), clipped };
        };
        const pathLeaf = leafInfo(leaf(expected.path));
        const hashLeaf = leafInfo(leaf(expected.hash));
        const numbered = items.find(item => item.textContent?.includes('Second item'))!;
        return {
          styles,
          widths: items.map(item => item.clientWidth),
          overflows: items.map(item => item.scrollWidth - item.clientWidth),
          lefts: items.map(item => Math.round(item.getBoundingClientRect().left)),
          pathLeaf,
          hashLeaf,
          markersVisible: items.map(item => { const marker = getComputedStyle(item, '::marker'); return marker.content !== 'none' && marker.content !== '""' && marker.content !== "''" && visibleColor(marker.color) && marker.visibility !== 'hidden'; }),
          listStyles: items.map(item => getComputedStyle(item).listStyleType),
          nested: quotes.length === 2 && quotes[1].parentElement?.closest('blockquote') === quotes[0],
          orderedStart: root.querySelector('blockquote ol')?.getAttribute('start'),
          markerClearance: numbered.getBoundingClientRect().left - quotes[0].getBoundingClientRect().left - styles[0].border - markerWidth,
          pageOverflow: document.documentElement.scrollWidth - innerWidth,
          rootOverflow: root.scrollWidth - root.clientWidth,
        };
      }, { path: longPath, hash: longHash });
      expect(info.styles).toHaveLength(2);
      for (const style of info.styles) {
        expect(style.border, 'quotes keep a visible line').toBeGreaterThan(0);
        expect(style.borderStyle).toBe('solid');
        expect(style.visible, 'the quote line is not transparent').toBe(true);
        expect(style.opacity, 'the quote line is opaque').toBe('1'); expect(style.visibility).toBe('visible');
        expect(style.padding, 'quotes keep readable inner padding').toBeGreaterThan(0);
      }
      expect(info.nested, 'the inner quote is nested inside the outer quote').toBe(true);
      expect(info.orderedStart, 'quoted numbered list keeps its 9 start').toBe('9');
      expect(info.widths).toHaveLength(4);
      expect(info.pathLeaf.text).toContain(longPath); expect(info.hashLeaf.text).toContain(longHash);
      expect(info.pathLeaf.lines, 'the long path wraps across visible lines').toBeGreaterThanOrEqual(2);
      expect(info.hashLeaf.lines, 'the long hash wraps across visible lines').toBeGreaterThanOrEqual(2);
      expect(info.pathLeaf.clipped, 'the path stays inside its item and the grounds').toBe(false);
      expect(info.hashLeaf.clipped, 'the hash stays inside its item and the grounds').toBe(false);
      for (const itemWidth of info.widths) expect(itemWidth, 'quotes and nested lists keep most of the ordinary line').toBeGreaterThanOrEqual(ordinaryWidth * 0.8);
      for (const overflow of info.overflows) expect(overflow).toBe(0);
      expect(info.markerClearance, 'the 10. marker stays clear of the quote line').toBeGreaterThan(0);
      expect(info.listStyles.every(style => style !== 'none'), 'quoted lists keep their markers').toBe(true);
      expect(info.markersVisible.every(Boolean), 'quoted list markers render visibly').toBe(true);
      expect(info.pageOverflow, 'the phone page never scrolls sideways').toBeLessThanOrEqual(0); expect(info.rootOverflow, 'grounds never scroll sideways').toBeLessThanOrEqual(0);
      return { html, widths: info.widths, lefts: info.lefts };
    };
    const geometry = () => page.evaluate(() => {
      const body = document.querySelector('.pane-body') as HTMLElement;
      const paneEl = document.querySelector('.pane') as HTMLElement;
      return { scrollX, bodyLeft: body.scrollLeft, bodyOverflow: body.scrollWidth - body.clientWidth, paneOverflow: paneEl.scrollWidth - paneEl.clientWidth, docOverflow: document.documentElement.scrollWidth - innerWidth };
    });
    const cdp = await page.context().newCDPSession(page);
    for (const width of [390, 320]) {
      const before = await measure(page, width);
      const box = await before.html.boundingBox();
      expect(box).not.toBeNull();
      const viewport = page.viewportSize()!;
      const x = Math.round(box!.x + box!.width / 2);
      const y = Math.round(Math.min(Math.max(box!.y + 40, 1), viewport.height - 40));
      expect(x).toBeGreaterThan(0); expect(x).toBeLessThan(viewport.width);
      expect(y).toBeGreaterThan(0); expect(y).toBeLessThan(viewport.height);
      for (const xDistance of [120, -120]) {
        await cdp.send('Input.synthesizeScrollGesture', { x, y, xDistance, yDistance: 0, gestureSourceType: 'touch', speed: 800 });
        const g = await geometry(); expect(g, 'a sideways swipe leaves page, pane and body unscrolled').toMatchObject({ scrollX: 0, bodyLeft: 0, docOverflow: 0 });
        expect(g.bodyOverflow, 'body does not scroll sideways').toBeLessThanOrEqual(1); expect(g.paneOverflow, 'pane does not scroll sideways').toBeLessThanOrEqual(1);
        const after = await measure(page, width);
        expect({ widths: after.widths, lefts: after.lefts }, 'a sideways swipe leaves quoted widths and positions unchanged').toEqual({ widths: before.widths, lefts: before.lefts });
      }
      await pane.getByRole('button', { name: 'Hide grounds' }).click();
      await expect(before.html).toHaveCount(0);
      await pane.getByRole('button', { name: 'Read grounds large' }).click();
      const reopened = await measure(page, width);
      expect({ widths: reopened.widths, lefts: reopened.lefts }, 'reopening grounds restores the same widths and positions').toEqual({ widths: before.widths, lefts: before.lefts });
    }
    for (const hasTouch of [false, true]) {
      const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, hasTouch });
      try {
        const wide = await context.newPage();
        await f.openAuthenticated(wide, `/agent-company/other/${thread}`);
        const widePane = wide.getByRole('complementary', { name: 'Selected conversation' });
        await widePane.getByRole('button', { name: 'Read grounds large' }).click();
        const quote = await wide.locator('.grounds-html blockquote').first().evaluate(el => {
          const style = getComputedStyle(el);
          return { border: parseFloat(style.borderInlineStartWidth), padding: parseFloat(style.paddingInlineStart), margin: parseFloat(style.marginInlineStart) };
        });
        if (hasTouch) { expect(quote.border, 'wide coarse-pointer grounds use the compact quote cue').toBeGreaterThan(0); expect(quote.padding).toBeGreaterThan(0); }
        else { expect(quote.border, 'fine-pointer desktop keeps its existing quote spacing').toBe(0); expect(quote.margin, 'fine-pointer desktop keeps the original 40px quote margin').toBeGreaterThanOrEqual(39); }
      } finally { await context.close(); }
    }
  } finally { await f.closeRouted(page); }
});

test('long hashes, paths, code and tables in a 390px conversation never create horizontal scrolling', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const original = 'go to goals 는 왜 있는거지? 바로 밑에 잇는데';
    const thread = (await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: original, session: 'fixture-codex' })).result.thread as string;
    const longHash = 'a'.repeat(64);
    const longPath = '/srv/agent-company/evidence/landing-587/review-very-long-folder-name/terminal-under-load.log:12345';
    // Both reply bodies are copied from ws-daffb523-db20-453d-8b8b-e840f131f7a2-thread; the premortem notice
    // carries that thread's long task/report/session ids, and the question adds a hash, path, code and table.
    await f.apply('fixture-codex', { operation: 'comment', thread, body: '결정 카드가 많이 쌓이면 휴대폰에서 Goals가 여러 화면 아래로 밀려서 한 번에 건너뛰도록 만든 버튼입니다. 당시 390px 화면에서 결정 10건이면 Goals가 위에서 2,209px 지점에 있었습니다. 현재 코드는 Goals가 화면에 이미 보이는지 확인하지 않고 페이지에 존재하면 버튼을 표시합니다. 그래서 지금처럼 바로 아래에 있을 때는 불필요합니다. 목표 제목과 첫 항목이 이미 보일 때는 숨기는 편이 좋겠습니다.' });
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Goal premortem ws-open-less-waiting-20261210-mission · accepted 190 → 190. Task ws-state-build-c90091feb9610596a0aabb23d34b9f33 report ws-ar-65db0bdbd2793fcf-2-report-bba1bc6177 since 2026-12-18T02:32:03.867Z, judge codex-agent-company. Check the current goal board for the next action before intervening. ' + longHash + ' ' + longPath });
    await f.enroll();
    await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: `긴 토큰 ${longHash} 확인`, options: ['A'], respondent: 'commander', affects: [], supersedes: null, grounds: `1. Log path ${longPath}\n2. Hash \`${longHash}\`\n\n\`\`\`\n${longPath} ${longHash}\n\`\`\`\n\n| Column | Value |\n|---|---|\n| hash | ${longHash} |` });
    await page.setViewportSize({ width: 390, height: 844 });
    await f.connect(page);
    await page.goto(`${f.origin}/agent-company/other/${thread}`);
    const pane = page.getByRole('complementary', { name: 'Selected conversation' });
    await pane.getByRole('button', { name: 'Read grounds large' }).click();
    const measure = () => page.evaluate(() => {
      const body = document.querySelector('.pane-body') as HTMLElement;
      const paneEl = document.querySelector('.pane') as HTMLElement;
      const prose = [...document.querySelectorAll<HTMLElement>('.pane-body .prose, .pane-body .grounds')];
      return {
        page: document.documentElement.scrollWidth - innerWidth,
        body: body.scrollWidth - body.clientWidth,
        pane: paneEl ? paneEl.scrollWidth - paneEl.clientWidth : 0,
        widest: Math.max(0, ...prose.map(el => Math.round(el.getBoundingClientRect().right))),
        inner: Math.round(innerWidth),
      };
    });
    const m = await measure();
    expect(m.page, 'no horizontal page scroll').toBeLessThanOrEqual(0);
    expect(m.body, 'conversation body does not scroll sideways').toBeLessThanOrEqual(1);
    expect(m.pane, 'pane does not scroll sideways').toBeLessThanOrEqual(1);
    expect(m.widest).toBeLessThanOrEqual(m.inner + 1);
    await expect(pane).toContainText(longHash);
    await expect(pane).toContainText(longPath);
    await expect(pane.locator('pre, code').filter({ hasText: longPath }).first()).toBeVisible();
  } finally { await f.closeRouted(page); }
});

for (const width of [390, 1280]) {
  test(`the conversation header keeps only Close and an attached receiver's Terminal link at ${width}px`, async ({ page }) => {
    const f = new Fixture();
    try {
      await page.setViewportSize({ width, height: width === 390 ? 844 : 800 });
      await f.start(); await f.connect(page);
      const thread = await f.say(page, 'Open this conversation header.');
      const owner = pane(page).locator('.owner');
      const controls = () => owner.locator('button, a').evaluateAll(els => els.map(el => el.getAttribute('aria-label') ?? el.textContent?.trim() ?? ''));
      let linked = false;
      await page.route('**/api/state*', async route => {
        const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '' } });
        const state = await response.json();
        const panes = linked ? { [thread]: { host: 'fixture', pane: '%1' } } : {};
        const seat = { enabled: false, skip: [], version: 0, reason: null, machines: [{ host: 'fixture', local: true, fresh: true, checked_at: Date.now(), agents: [] }] };
        await route.fulfill({ response, json: { ...state, overlord: 'https://overlord.test', seat, panes } });
      });
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await expect(page.getByRole('button', { name: 'Tokens', exact: true })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Machines', exact: true })).toBeVisible();
      expect(await controls()).toEqual(['Close conversation']);
      await expect(owner.getByRole('link', { name: 'Open the terminal', exact: true })).toHaveCount(0);
      linked = true;
      await page.evaluate(() => window.dispatchEvent(new Event('online')));
      await expect(owner.getByRole('link', { name: 'Open the terminal', exact: true })).toBeVisible();
      expect((await controls()).sort()).toEqual(['Close conversation', 'Open the terminal']);
      await expect(pane(page).getByRole('button', { name: /Show quota panel|Show host panel|Home|Done/ })).toHaveCount(0);
    } finally { await f.closeRouted(page); }
  });
}
