<script module lang="ts">
  import { tick } from 'svelte';

  /** A plain primary click on a reader link of this workspace. Read in the capture phase, so SvelteKit never starts its own navigation for it. */
  export function readerClick(event: MouseEvent, root: string) {
    if (event.defaultPrevented || event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    const link = event.target instanceof Element && event.target.closest<HTMLAnchorElement>('a[data-reader]');
    if (link && link.origin === location.origin && link.pathname === root) return link;
  }

  // Keep the caller mounted. A fresh tab has no in-memory list to return to.
  export function readerRoute() {
    const reading = () => typeof location !== 'undefined' && ['wiki', 'read'].some(key => new URLSearchParams(location.search).has(key));
    let active = $state(reading());
    // The list outlives Reader. Only a new push truncates its forward history.
    let last = $state<number>(typeof history === 'undefined' ? 0 : history.state?.readingIndex ?? 0);
    function push(href: string, index: number) {
      history.pushState({ ...history.state, readingIndex: index }, '', href);
      last = index;
    }
    let caller: WeakRef<HTMLElement> | undefined;
    // A refresh can redraw or reuse the clicked link while it is hidden: find the same link in the same message, report or reply again.
    // A button opener (a Files row) has no href: null matches null, so it is focused again while it is connected.
    let place: { scope?: string; href: string | null } | undefined;
    let source = $state<'Links' | 'Back'>();
    function open(href: string, from: HTMLElement, label?: 'Links' | 'Back') {
      caller = new WeakRef(from);
      const scope = from.closest<HTMLElement>('[data-entry], [data-reference-scope]');
      const [name, value] = scope?.dataset.entry != null ? ['data-entry', scope.dataset.entry] : ['data-reference-scope', scope?.dataset.referenceScope];
      place = { scope: value != null ? `[${name}="${CSS.escape(value)}"]` : undefined, href: from.getAttribute('href') };
      source = label;
      push(href, 0);
      active = true;
    }
    function returned() {
      const link = caller?.deref();
      if (link?.isConnected && link.getAttribute('href') === place?.href) return link.focus();
      // Never focus a reused link that now leads elsewhere.
      const scope = place?.scope ? document.querySelector<HTMLElement>(place.scope) : null;
      const again = place?.href != null ? scope?.querySelector<HTMLElement>(`a[href="${CSS.escape(place.href)}"]`) : undefined;
      if (again) again.focus();
      else scope?.scrollIntoView({ block: 'center' });
    }
    return {
      push,
      get last() { return last; },
      get active() { return active; },
      get embedded() { return !!caller; },
      /** Where a reader opened from a board link returns; lists name themselves. */
      get source() { return source; },
      open: (href: string, from: HTMLElement) => open(href, from),
      /** Opens a reader link outside the reader in place, keeping the board. Without the full board the link loads the page as before. */
      take(event: MouseEvent, root: string, ready: boolean) {
        const link = ready && readerClick(event, root);
        if (!link || link.closest('main.reader-stage')) return;
        event.preventDefault();
        open(link.href, link, link.closest('.links') ? 'Links' : 'Back');
      },
      popped() {
        const wasReading = active;
        active = reading();
        if (wasReading && !active) void tick().then(returned);
        return active || wasReading;
      },
    };
  }
</script>
<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import WikiArticle from './WikiArticle.svelte';
  import { position, restore } from './release.svelte.ts';
  import { readerLinks } from './readerLinks.ts';
  import type { Workspace } from './workspace.ts';
  let { route, root, data, token, origin, boardFailed, download, disabled, loadImage }: {
    route: ReturnType<typeof readerRoute>; origin?: 'Files' | 'Links' | 'Back'; root: string; data: Workspace | null; token: string; boardFailed: boolean; loadImage: (id: string) => Promise<string>; download: (id: string, title: string) => Promise<void>; disabled: boolean;
  } = $props();

  const links = $derived(readerLinks(data, root));
  let url = $state.raw(new URL(location.href));
  const initial: number = history.state?.readingIndex ?? 0;
  let index = $state(initial);
  const positions = new Map<number, ReturnType<typeof position>>();
  const id = $derived(url.searchParams.get('wiki') ?? '');

  onMount(() => {
    history.replaceState({ ...history.state, readingIndex: index }, '');
  });

  let readable = false;
  function visit(next: number) {
    if (readable) positions.set(index, position('.reader-stage'));
    readable = false;
    index = next;
    url = new URL(location.href);
  }
  function follow(event: MouseEvent) {
    const link = readerClick(event, root);
    if (!link?.closest('main.reader-stage')) return;
    event.preventDefault();
    for (let i = index + 1; i <= route.last; ++i) positions.delete(i);
    route.push(link.href, index + 1);
    visit(route.last);
  }
  function ready(article: HTMLElement) {
    const stage = article.closest('main')!;
    stage.scrollTop = 0;
    article.focus({ preventScroll: true });
    readable = true;
    const saved = positions.get(untrack(() => index));
    if (saved) return restore('.reader-stage', saved);
    const section = new URLSearchParams(location.search).get('section');
    if (!section) return;
    void tick().then(() => {
      if (!article.isConnected) return;
      for (const h of article.querySelectorAll<HTMLElement>('.markdown :is(h1,h2,h3,h4,h5,h6)')) {
        const slug = h.textContent.trim().toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replace(/ +/g, '-');
        if (slug === section.toLowerCase()) { h.scrollIntoView({ block: 'start' }); break; }
      }
    });
  }
</script>

<svelte:window onpopstate={() => history.state?.readingIndex != null && visit(history.state.readingIndex)} onclickcapture={follow} />
{#key url}
  <WikiArticle {root} {data} {id} {download} {disabled} reader={{ url, origin, depth: index, links, token, boardFailed, loadImage, ready, back: index > 0, forward: index < route.last }} />
{/key}
