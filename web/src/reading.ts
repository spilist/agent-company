const layouts = new WeakMap<Element, () => void>();

/** A release can save or restore before the browser delivers a pending resize. */
export function syncConversationLayout(box: Element) {
  layouts.get(box)?.();
}

/** WebKit truncates scrollTop writes. Round both directions alike so opposite shifts cancel. */
export function shiftConversation(box: Element, delta: number) {
  box.scrollTop += Math.sign(delta) * Math.round(Math.abs(delta));
}

/** Keep the visible line in the pane through late images, reports, and composer resizes. */
export function followConversation(content: HTMLElement, follow: (live: boolean) => void, decision: boolean) {
  const box = content.parentElement!;
  let live = !decision;
  let anchor: Element | undefined;
  let top = 0;
  let message: Element | null | undefined;
  let messageTop = 0;
  let readerTop = 0;
  let lastScroll = box.scrollTop;
  let height = box.clientHeight;
  let screen = innerHeight;

  function remember() {
    height = box.clientHeight;
    screen = innerHeight;
    lastScroll = box.scrollTop;
    const rect = box.getBoundingClientRect();
    readerTop = rect.top;
    if (live) { anchor = undefined; return; }
    const focused = document.activeElement;
    anchor = focused && content.contains(focused) && focused.matches('textarea:focus')
      ? focused
      : document.elementsFromPoint(rect.left + rect.width / 2, rect.top + 24)
          .find(el => el !== content && content.contains(el));
    if (anchor?.closest('[data-preview="true"]')) anchor = [...content.querySelectorAll('.options')].find(row => {
      const { top, bottom } = row.getBoundingClientRect();
      return top < rect.bottom && bottom > rect.top;
    }) ?? anchor;
    top = anchor?.getBoundingClientRect().top ?? 0;
    message = anchor?.closest('article');
    messageTop = message?.getBoundingClientRect().top ?? 0;
  }

  function scrolled() {
    if (box.scrollTop === lastScroll) return;
    const atBottom = box.scrollHeight - box.clientHeight - box.scrollTop <= 1;
    if (screen !== innerHeight && !atBottom) return;
    // A dock can expand and shrink before one resize callback, leaving a clamp above
    // the bottom. A notice moves the pane itself and may coincide with reading up.
    if (height !== box.clientHeight && (atBottom || box.getBoundingClientRect().top === readerTop)) return;
    live = !decision && atBottom;
    follow(live);
    remember();
  }

  function layout() {
    // The browser can move the scroll position before delivering the scroll event.
    if (box.scrollTop !== lastScroll) scrolled();
    if (message && !content.contains(anchor!)) { anchor = message; top = messageTop; }
    // Opening a dock reveals the new field. The old reading anchor must not undo that scroll.
    const focused = content.querySelector('textarea:focus');
    if (focused && focused !== anchor) return remember();
    if (live && !focused && !content.querySelector('.keyboard-open')) box.scrollTop = box.scrollHeight;
    else if (anchor && content.contains(anchor)) {
      // When the quota row takes space above a visible answer, keep its
      // keyboard dismissal in reach without undoing an intentional scroll.
      const field = focused === anchor && focused.closest('.keyboard-open');
      const y = anchor.getBoundingClientRect().top;
      if (field && top >= readerTop && top < readerTop + height && box.clientHeight < height) {
        top = Math.max(top, box.getBoundingClientRect().top + y - field.getBoundingClientRect().top);
      }
      shiftConversation(box, y - top);
    }
    remember();
  }

  function holdOpened(event: Event) {
    const summary = (event.target as Element).closest('summary');
    if (!summary) return;
    live = false;
    remember();
    anchor = summary;
    top = summary.getBoundingClientRect().top;
    message = summary.closest('article');
    messageTop = message?.getBoundingClientRect().top ?? 0;
  }
  function toggled() {
    live = !decision && box.scrollHeight - box.clientHeight - box.scrollTop <= 1;
    follow(live);
    remember();
  }

  follow(live);
  layout();
  layouts.set(box, layout);
  const sizes = new ResizeObserver(layout);
  sizes.observe(content);
  sizes.observe(box);
  box.addEventListener('scroll', scrolled);
  content.addEventListener('click', holdOpened);
  content.addEventListener('toggle', toggled, true);
  return {
    readDecision() {
      decision = true;
      live = false;
      follow(false);
      remember();
    },
    jump() {
      decision = false;
      live = true;
      box.scrollTop = box.scrollHeight;
      follow(true);
      remember();
    },
    destroy() { layouts.delete(box); sizes.disconnect(); box.removeEventListener('scroll', scrolled); content.removeEventListener('click', holdOpened); content.removeEventListener('toggle', toggled, true); },
  };
}

export function landOn(message: Element) {
  const box = message.closest('.pane-body');
  if (box) syncConversationLayout(box);
  message.scrollIntoView({ block: 'start' });
  if (box) syncConversationLayout(box);
}

export const whenShown = (tell: () => void) => (node: Element) => {
  let shown = false;
  const check = () => { if (shown && !document.hidden) { stop(); tell(); } };
  const observer = new IntersectionObserver(rows => { shown = rows.at(-1)!.isIntersecting; check(); }, { root: node.closest('.pane-body'), rootMargin: '-24px 0px' });
  const stop = () => { observer.disconnect(); document.removeEventListener('visibilitychange', check); };
  observer.observe(node);
  document.addEventListener('visibilitychange', check);
  return stop;
};
