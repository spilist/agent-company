import { type Locator, type Page, type TestInfo } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

/** Two phone heights with touch and one desktop size; each name starts its screenshots. */
export const sizes = [['p664', 390, 664, true], ['p844', 390, 844, true], ['d1280', 1280, 800, false]] as const;
export const longBoard = ['Alpha plan', ...Array.from({ length: 8 }, (_, i) => 'More work ' + i)];
export const pane = (page: Page) => page.getByRole('complementary', { name: 'Selected conversation', exact: true });
export const open = (page: Page, title: string) => page.getByRole('button', { name: `Open conversation: ${title}`, exact: true }).or(page.getByRole('link', { name: `Open conversation: ${title}`, exact: true })).click();
/** The written messages of the open conversation. */
export const kept = (page: Page) => pane(page).getByRole('group', { name: 'Written message', exact: true });
export const message = (page: Page) => pane(page).getByRole('textbox', { name: 'Message', exact: true });
/** The composer's send button, whatever it currently says it sends. */
export const send = (page: Page) => pane(page).locator('button.send');

export async function started(page: Page, bodies = ['Alpha plan', 'Beta plan']) {
  const f = new Fixture();
  try {
    await f.start();
    for (const body of bodies) await f.apply('commander', { operation: 'discuss', target: { kind: 'main' }, body, session: 'fixture-codex' });
    await f.connect(page);
    await f.zoom(page);
    return f;
  } catch (error) {
    await f.close();
    throw error;
  }
}
/** A screenshot kept with the test's results and, when AC_SHOTS names a folder, there for the report. */
export async function shot(page: Page, info: TestInfo, name: string) {
  const capture = await page.screenshot({ path: info.outputPath(`${name}.png`) });
  if (process.env.AC_SHOTS) await page.screenshot({ path: `${process.env.AC_SHOTS}/${name}.png` });
  return capture;
}
/** Whether an element lies wholly inside the visible page. */
export const onScreen = (page: Page, selector: ReturnType<Page['locator']>) => selector.evaluate(el => { const r = el.getBoundingClientRect(); return r.height > 0 && r.top >= 0 && r.bottom <= innerHeight + 0.5 && r.left >= 0 && r.right <= innerWidth + 0.5; });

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
