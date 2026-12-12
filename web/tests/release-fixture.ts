import type { Locator, Page } from '@playwright/test';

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
