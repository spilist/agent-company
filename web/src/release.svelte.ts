import { version } from '$app/env';
import { shiftConversation, syncConversationLayout } from './reading.ts';
import type { ImageRef } from './workspace.ts';

const attemptKey = 'ac.release.attempt';
const positionKey = 'ac.release.position';
type View = 'boards' | 'recent' | 'links';

function origin(box: Element) {
  return box.matches('.pane-body') ? 0 : box.getBoundingClientRect().top;
}

// The open lists of a view marked data-keep-open, each named by the summaries that enclose it.
function folds(box: Element) {
  return Array.from(box.querySelectorAll<HTMLDetailsElement>('[data-keep-open] details'), details => {
    const names = [];
    for (let at: HTMLDetailsElement | null = details; at; at = at.parentElement?.closest('details') ?? null) {
      names.unshift(at.querySelector(':scope > summary')?.textContent?.trim());
    }
    return { name: JSON.stringify(names), details };
  });
}

/** Which lists of a view marked data-keep-open are open, to give back to reopen. */
export function openLists(box: Element) {
  return folds(box).map(({ name, details }) => [name, details.open] as const);
}

/** Opens and closes the lists as they were saved; a list without a saved state keeps its own. */
export function reopen(box: Element, saved?: ReturnType<typeof openLists>) {
  const open = new Map(saved);
  for (const { name, details } of folds(box)) {
    const kept = open.get(name);
    if (kept !== undefined) details.open = kept;
  }
}

export function position(selector: string) {
  const box = document.querySelector(selector);
  if (!box) return;
  const open = openLists(box);
  syncConversationLayout(box);
  if (selector === '.pane-body' && box.scrollHeight - box.clientHeight - box.scrollTop <= 1) return;
  const top = box.getBoundingClientRect().top;
  const article = box.querySelector('.reader .markdown');
  if (article && box.scrollTop) {
    const column = article.getBoundingClientRect();
    let line = top;
    for (const nav of box.querySelectorAll('.reader > nav')) {
      const rect = nav.getBoundingClientRect();
      if (rect.left < column.right && rect.right > column.left) line = Math.max(line, rect.bottom);
    }
    const block = Array.from(article.children).findIndex(el => el.getBoundingClientRect().bottom > line);
    if (block >= 0) return { scroll: box.scrollTop, block, offset: article.children[block].getBoundingClientRect().top - top, open };
  }
  const anchor = Array.from(box.querySelectorAll<HTMLElement>('[data-entry], [data-thread]'))
    .find(el => el.getBoundingClientRect().bottom > top);
  return { scroll: box.scrollTop, id: anchor?.dataset.entry ?? anchor?.dataset.thread,
    offset: anchor && anchor.getBoundingClientRect().top - origin(box), open };
}

export function restore(selector: string, saved: ReturnType<typeof position>) {
  const box = document.querySelector(selector);
  if (!box || !saved) return;
  // Reopen the lists first so the scroll below lands on the same rows. A position saved by an older release has none.
  reopen(box, saved.open);
  syncConversationLayout(box);
  const article = box.querySelector('.reader .markdown');
  const block = article && saved.block !== undefined && article.children[saved.block];
  if (block && saved.offset !== undefined) {
    // Fonts and diagrams above the visible text can still change the layout.
    // Stop compensating as soon as the reader takes control.
    const offset = saved.offset;
    const align = () => {
      const delta = block.getBoundingClientRect().top - box.getBoundingClientRect().top - offset;
      if (Math.abs(delta) >= 0.5) box.scrollTop += delta;
    };
    const observer = new ResizeObserver(align);
    const events = new AbortController();
    function finish() { observer.disconnect(); events.abort(); }
    for (const type of ['wheel', 'pointerdown', 'touchstart', 'keydown', 'click', 'pagehide']) {
      window.addEventListener(type, finish, { capture: true, passive: true, signal: events.signal });
    }
    observer.observe(article);
    align();
    return finish;
  }
  const id = saved.id && CSS.escape(saved.id);
  const anchor = id && box.querySelector(`[data-entry="${id}"], [data-thread="${id}"]`);
  if (anchor && saved.offset !== undefined) {
    const delta = anchor.getBoundingClientRect().top - origin(box) - saved.offset;
    if (selector === '.pane-body') shiftConversation(box, delta);
    else box.scrollTop += delta;
  } else box.scrollTop = saved.scroll;
  box.dispatchEvent(new Event('scroll'));
}

export class PageRelease {
  ready = $state(false);
  private uploads = 0;
  private editor: Element | null = null;
  private settingsEdits = new WeakMap<Element, number>();
  private pressing = false;
  private choosing = false;
  private checking?: AbortController;
  private navigating = false;

  readonly version = version;
  constructor(private root: string, private writing: () => boolean, private terminalOpen: () => boolean, private view: () => View, private actor: () => string | undefined) {}

  async upload(file: File, endpoint: string, token: string): Promise<ImageRef> {
    if (file.size > 8 * 1024 * 1024) throw new Error('Use an image smaller than 8 MiB.');
    ++this.uploads;
    try {
      const response = await fetch(`${endpoint}/images`, { method: 'POST', headers: { Authorization: `Bearer ${token}` }, body: file, signal: AbortSignal.timeout(30000) });
      const result = await response.json();
      if (!response.ok) throw new Error(result.error ?? 'The image could not be preserved.');
      return { ...result, client_release: this.version };
    } finally { --this.uploads; }
  }

  /** Whether this load resumes a position saved before a release reload. */
  get resuming() {
    try { return !!sessionStorage.getItem(positionKey); } catch { return false; /* @recovery Without storage there is no saved position. */ }
  }

  restore(actor: string, setView: (view: View) => void) {
    const raw = sessionStorage.getItem(positionKey);
    if (!raw) return;
    sessionStorage.removeItem(positionKey);
    let saved;
    try { saved = JSON.parse(raw); } catch { return; }
    // Another account never inherits this view, its scroll or its open lists; null names no account, and an older release saved none.
    if (saved?.url !== location.href || (saved.actor !== undefined && saved.actor !== actor)) return;
    setView(saved.view);
    requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => {
      if (saved.url !== location.href) return;
      restore('.stage', saved.stage);
      restore('.pane-body', saved.pane);
    })));
  }

  private async check() {
    this.checking?.abort();
    if (document.hidden || this.navigating) return;
    const controller = this.checking = new AbortController();
    try {
      const response = await fetch(`${this.root}_app/version.json`, {
        cache: 'no-store', signal: AbortSignal.any([controller.signal, AbortSignal.timeout(2800)])
      });
      if (!response.ok) return;
      const next = (await response.json()).version;
      if (controller.signal.aborted || document.hidden || typeof next !== 'string' || !/^[a-f0-9]{40}$/.test(next)) return;
      // Showing a pending notice on terminal close shifts the reading position before it is saved.
      this.ready = !this.terminalOpen() && next !== this.version;
      const pair = this.version + ':' + next;
      if (sessionStorage.getItem(attemptKey) === pair) return;
      sessionStorage.removeItem(attemptKey);
      if (!this.ready || this.pressing || this.choosing || this.uploads || this.writing()) return;
      const active = document.activeElement;
      if (active && (active === this.editor || (active instanceof HTMLTextAreaElement && active.inputMode === 'none' && active.value))) return;
      if (Array.from(document.querySelectorAll('.company-settings form')).some(form => this.settingsEdits.has(form))) return;
      if (document.querySelector('.amend, [aria-busy=true]')) return;
      sessionStorage.setItem(positionKey, JSON.stringify({ url: location.href, actor: this.actor() ?? null, view: this.view(),
        stage: position('.stage'), pane: position('.pane-body') }));
      sessionStorage.setItem(attemptKey, pair);
      this.navigating = true;
      location.reload();
    } catch { /* @recovery The next poll retries after a restart or an incomplete response. */ }
  }

  async saving(form: HTMLFormElement, result: Promise<boolean>) {
    const edit = this.settingsEdits.get(form);
    const saved = await result;
    if (saved && this.settingsEdits.get(form) === edit) this.settingsEdits.delete(form);
    return saved;
  }

  settled(sent = false) {
    if (sent && this.editor instanceof HTMLTextAreaElement && !this.editor.value) this.editor = null;
    if (this.ready && !this.pressing && !this.writing() && this.editor !== document.activeElement) void this.check();
  }

  watch() {
    const events = new AbortController();
    const options = { signal: events.signal, capture: true };
    const wake = () => { if (document.hidden) this.pressing = false; void this.check(); };
    const edit = (event: Event) => {
      const field = event.target;
      if (!(field instanceof Element)) return;
      const form = event.type === 'input' && field.closest('.company-settings form');
      if (form) this.settingsEdits.set(form, (this.settingsEdits.get(form) ?? 0) + 1);
      if (field.matches('textarea, input:not([type=file]), [contenteditable=true]')) this.editor = field;
    };
    document.addEventListener('input', edit, options);
    document.addEventListener('click', event => {
      if (event.target instanceof HTMLInputElement && event.target.type === 'file') this.choosing = true;
      else edit(event);
    }, options);
    const picked = () => { this.choosing = false; };
    document.addEventListener('change', picked, options);
    document.addEventListener('cancel', picked, options);
    document.addEventListener('keydown', edit, options);
    document.addEventListener('compositionstart', edit, options);
    document.addEventListener('pointerdown', event => { this.pressing = true; edit(event); }, options);
    const release = () => { this.pressing = false; this.settled(); };
    document.addEventListener('pointerup', () => setTimeout(release, 0), options);
    document.addEventListener('pointercancel', release, options);
    document.addEventListener('focusout', () => { if (!this.pressing) this.settled(); }, options);
    document.addEventListener('visibilitychange', wake, options);
    window.addEventListener('pageshow', wake, options);
    window.addEventListener('online', wake, options);
    const timer = setInterval(wake, 3000);
    wake();
    return () => { events.abort(); this.checking?.abort(); clearInterval(timer); };
  }
}
