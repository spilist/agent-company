<script module lang="ts">
  import { tick } from 'svelte';

  // Keep the caller mounted. A fresh tab has no in-memory list to return to.
  export function readerRoute() {
    const reading = () => typeof location !== 'undefined' && ['wiki', 'read'].some(key => new URLSearchParams(location.search).has(key));
    let active = $state(reading());
    let caller: WeakRef<HTMLElement> | undefined;
    return {
      get active() { return active; },
      get embedded() { return !!caller; },
      open(href: string, from: HTMLElement) {
        caller = new WeakRef(from);
        history.pushState({ ...history.state, readingIndex: 0 }, '', href);
        active = true;
      },
      popped() {
        const wasReading = active;
        active = reading();
        if (wasReading && !active) void tick().then(() => caller?.deref()?.focus());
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
  let { root, data, token, origin, boardFailed, download, disabled, loadImage }: {
    origin?: 'Files' | 'Links' | 'Back'; root: string; data: Workspace | null; token: string; boardFailed: boolean; loadImage: (id: string) => Promise<string>; download: (id: string, title: string) => Promise<void>; disabled: boolean;
  } = $props();

  const links = $derived(readerLinks(data, root));
  let url = $state.raw(new URL(location.href));
  const initial: number = history.state?.readingIndex ?? 0;
  let index = $state(initial);
  let last = $state(initial);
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
    if (event.defaultPrevented || event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    const link = event.target instanceof Element && event.target.closest<HTMLAnchorElement>('main.reader-stage a[data-reader]');
    if (!link || link.origin !== location.origin || link.pathname !== root) return;
    event.preventDefault();
    for (let i = index + 1; i <= last; ++i) positions.delete(i);
    last = index + 1;
    history.pushState({ ...history.state, readingIndex: last }, '', link.href);
    visit(last);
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

<svelte:window onpopstate={() => history.state?.readingIndex != null && visit(history.state.readingIndex)} onclick={follow} />
{#key url}
  <WikiArticle {root} {data} {id} {download} {disabled} reader={{ url, origin, depth: index, links, token, boardFailed, loadImage, ready, back: index > 0, forward: index < last }} />
{/key}
