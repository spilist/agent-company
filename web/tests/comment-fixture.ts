import { expect, type Locator, type Page, type TestInfo } from '@playwright/test';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

/** Two phone heights with touch and one desktop size; each name starts its screenshots. */
export const sizes = [['p664', 390, 664, true], ['p844', 390, 844, true], ['d1280', 1280, 800, false]] as const;
export const longBoard = ['Alpha plan', ...Array.from({ length: 8 }, (_, i) => 'More work ' + i)];
export const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
export const open = (page: Page, title: string) => page.getByRole('button', { name: `Open conversation: ${title}`, exact: true }).or(page.getByRole('link', { name: `Open conversation: ${title}`, exact: true })).click();
/** The written messages of the open conversation. */
export const kept = (page: Page) => pane(page).getByRole('group', { name: 'Written message', exact: true });
export const message = (page: Page) => pane(page).getByRole('textbox', { name: 'Message', exact: true });
/** The moment in which nothing under a second tap can act has passed. */
export const turned = (page: Page) => expect(pane(page).locator('.aim[aria-disabled]')).toHaveCount(0);
/** The conversation's one input, turned to its open decision by the person. */
export async function toAnswer(page: Page) {
  await pane(page).getByRole('button', { name: /^Answer the decision/ }).click();
  await expect(pane(page).getByRole('form', { name: 'Decision answer composer', exact: true })).toBeVisible();
  await turned(page);
}
/** The same input, turned back to the conversation by the person. */
export async function toMessage(page: Page) {
  await pane(page).getByRole('button', { name: /^(Write a message|Message · )/ }).click();
  await expect(message(page)).toBeVisible();
}
/** The composer's send button, whatever it currently says it sends. */
export const send = (page: Page) => pane(page).locator('button.send');

export async function started(page: Page, bodies = ['Alpha plan', 'Beta plan']) {
  const f = new Fixture();
  try {
    await f.start();
    for (const body of bodies) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' });
    await f.openAuthenticated(page, '/agent-company/other');
    await expect(page.getByRole('region', { name: 'Everything else zoomed in', exact: true })).toBeVisible();
    return f;
  } catch (error) {
    await f.close();
    throw error;
  }
}
// Explicit attachments always capture. Named screenshots used only for inspection
// stay available locally and via AC_SHOTS, but are not rendered on every hosted pass.
export async function captureShot(page: Page, info: TestInfo, name: string) {
  const file = `${name}.png`;
  const capture = await page.screenshot({ path: info.outputPath(file) });
  if (process.env.AC_SHOTS) await writeFile(join(process.env.AC_SHOTS, file), capture);
  return capture;
}

export async function shot(page: Page, info: TestInfo, name: string) {
  if (!process.env.CI || process.env.AC_SHOTS) await captureShot(page, info, name);
}
/** Whether an element lies wholly inside the visible page. */
export const onScreen = (page: Page, selector: ReturnType<Page['locator']>) => selector.evaluate(el => { const r = el.getBoundingClientRect(); return r.height > 0 && r.top >= 0 && r.bottom <= innerHeight + 0.5 && r.left >= 0 && r.right <= innerWidth + 0.5; });

export async function standalone(page: Page, f: Fixture, theme: 'light' | 'dark', surface: 'cover' | 'below' | 'translucent' | 'native' = 'cover') {
  await page.emulateMedia({ colorScheme: theme });
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'standalone', { value: true });
    const native = window.matchMedia.bind(window);
    window.matchMedia = query => native(query === '(display-mode: standalone)' ? 'all' : query);
    localStorage.setItem('overlord:vkb:lang', 'ko');
  });
  const top = surface === 'below' ? '0px' : '47px';
  // The short surface decouples the dynamic viewport from the large viewport.
  if (surface !== 'native') await page.route('**/*.css', async route => {
    const response = await route.fetch();
    const body = (await response.text()).replace(/env\(safe-area-inset-(top|bottom)(?:,[^)]*)?\)/g,
      (_, edge) => edge === 'top' ? top : '34px').replace(/100dvh/g, surface === 'cover' ? '100dvh' : '797px');
    await route.fulfill({ response, body });
  });
  await f.start();
  for (let i = 1; i <= 8; i++) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body: 'Review the next change on the board · ' + i, session: 'fixture-codex' });
  const thread = (await f.state()).comments[0].thread;
  await f.enroll();
  await f.frame(thread);
  await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Earlier discussion.\n'.repeat(35) });
  await f.apply('fixture-codex', { operation: 'question', thread, basis: (await f.thread(thread)).basis, body: 'Review the whole page?', options: ['Review now', 'Later'], respondent: 'commander', affects: [], supersedes: null });
  const measured = Date.now();
  await page.route('**/api/quotas', route => route.fulfill({ json: {
    updated_at: Date.now(),
    accounts: ['codex', 'codex', 'claude'].map((provider, i) => ({
      id: String(i), provider, current: true, updated_at: measured, windows: [{ label: i === 0 ? 'weekly' : '7d', remaining: i * 40, resets_at: null }],
    })),
  } }));
  const areas = Array.from({ length: 23 }, (_, i) => ({
    key: 'area:review-' + i, kind: 'area', repository: 'ac', title: 'Review area ' + (i + 1), threads: [], goals: [], readings: [],
  }));
  await page.route('**/api/state', async route => {
    if (route.request().headers()['ac-view'] === 'stats') return route.continue(); // Only the board's rows are rewritten here.
    const response = await route.fetch({ headers: { ...route.request().headers(), 'if-none-match': '', 'ac-base': '' } });
    const data = await response.json();
    Object.assign(data.threads[0].status, { also_needs_me: true, label: 'Awaiting judgement' });
    await route.fulfill({ response, json: { ...data, overlord: f.origin, boards: { ...data.boards, list: [...areas, ...data.boards.list] } }, headers: { ...response.headers(), etag: '' } });
  });
  await f.connect(page);
  await expect(page.locator('meta[name=viewport]')).toHaveAttribute('content', /viewport-fit=cover/);
  await expect(page.locator('meta[name=apple-mobile-web-app-status-bar-style]')).toHaveAttribute('content', 'black-translucent');
  if (surface !== 'native') {
    await expect(page.locator('html')).toHaveCSS('--st', top);
    await expect(page.locator('html')).toHaveCSS('--sb', '34px');
  }
  expect(await page.evaluate(() => [innerHeight, visualViewport?.height, visualViewport?.offsetTop])).toEqual([844, 844, 0]);
}

/** Give pending resize observers a full rendering cycle before measuring the message. */
export function afterLayout(page: Page) {
  return page.evaluate(() => new Promise<void>(done =>
    requestAnimationFrame(() => requestAnimationFrame(() => done()))));
}

/** Resolve the blur recheck in the same turn as notice insertion, before ResizeObserver. */
export function blurOnNotice(field: Locator, scrollTo?: number) {
  return field.evaluate((editor, target) => {
    const notice = new MutationObserver(() => {
      const banner = document.querySelector('.notice.update');
      if (!banner) return;
      notice.disconnect();
      const native = window.fetch;
      window.fetch = (url, init) => String(url).endsWith('/_app/version.json')
        ? Promise.resolve(Object.assign(new Response(), { json: async () => ({ version: 'a'.repeat(40) }) }))
        : native(url, init);
      if (target !== undefined) document.querySelector('.pane-body')!.scrollTop = target + banner.clientHeight;
      editor.blur();
    });
    notice.observe(document.querySelector('.top')!, { childList: true });
    window.dispatchEvent(new Event('online'));
  }, scrollTo);
}

/** Grow the draft thumbnail in the frame that restores the conversation. */
export function growThumbnailOnReload(page: Page) {
  return page.addInitScript(() => {
    function firstFrame() {
      if (!document.querySelector('.pane-body')) return void requestAnimationFrame(firstFrame);
      const thumb = document.querySelector<HTMLElement>('.thumb');
      if (thumb) {
        thumb.style.height = '20px';
        requestAnimationFrame(() => thumb.style.height = '56px');
      }
    }
    requestAnimationFrame(firstFrame);
  });
}

export async function readingPosition(page: Page, box: Locator) {
  await afterLayout(page);
  return box.evaluate(el => {
    const message = el.querySelectorAll<HTMLElement>('[data-entry]')[1];
    return { scroll: el.scrollTop, id: message.dataset.entry, top: message.getBoundingClientRect().top };
  });
}

// Request interception runs later than fetch. Measure both intervals on the page clock.
export function markSend(page: Page) {
  return send(page).evaluate(button => {
    button.addEventListener('click', () => performance.mark('send'), { once: true });
    const fetch = window.fetch;
    window.fetch = (...args) => {
      if (String(args[0]).endsWith('/api/commands')) {
        performance.mark('command');
        window.fetch = fetch;
      }
      return fetch(...args);
    };
  });
}

/** A choice of a decision once it has stood still on the screen long enough to be read, as a person presses it. */
export async function stood(button: Locator) {
  await button.scrollIntoViewIfNeeded();
  await button.evaluate(async (el: HTMLButtonElement) => {
    let at = '', since = 0;
    for (;;) {
      const { x, y } = el.getBoundingClientRect(), now = performance.now();
      if (`${x} ${y}` !== at) { at = `${x} ${y}`; since = now; }
      if (now - since >= 700 && !el.disabled) return;
      await new Promise(requestAnimationFrame);
    }
  });
  return button;
}
