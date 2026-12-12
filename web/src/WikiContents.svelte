<script lang="ts">
  let { headings }: { headings: HTMLElement[] } = $props();
  let active = $state(-1);
  let open = $state(false);
  let list: HTMLDivElement;
  let toggle: HTMLButtonElement;
  const label = (heading?: HTMLElement) => heading?.textContent?.trim() || 'Introduction';

  $effect(() => {
    const items = headings;
    const article = items[0].closest('article')!;
    const stage = article.closest('main')!;
    function track() {
      const bottom = stage.scrollTop + stage.clientHeight >= stage.scrollHeight - 1;
      const line = stage.getBoundingClientRect().top + parseFloat(getComputedStyle(items[0]).scrollMarginTop) + 2;
      active = bottom && stage.scrollTop > 0 ? items.length - 1 : items.findLastIndex(h => h.getBoundingClientRect().top <= line);
    }
    const observer = new ResizeObserver(track);
    observer.observe(article);
    observer.observe(stage);
    stage.addEventListener('scroll', track);
    track();
    return () => {
      observer.disconnect();
      stage.removeEventListener('scroll', track);
    };
  });

  $effect(() => {
    const item = list.children[active + 1] as HTMLElement;
    if (!item || (!open && !list.clientHeight)) return;
    if (item.offsetTop < list.scrollTop) list.scrollTop = item.offsetTop;
    else if (item.offsetTop + item.offsetHeight > list.scrollTop + list.clientHeight) {
      list.scrollTop = item.offsetTop + item.offsetHeight - list.clientHeight;
    }
  });

  function dismiss(event: KeyboardEvent) {
    if (open && event.key === 'Escape') {
      open = false;
      toggle.focus();
    }
  }

  function jump(heading?: HTMLElement) {
    open = false;
    if (!heading) { list.closest('main')!.scrollTo(0, 0); toggle.focus({ preventScroll: true }); return; }
    heading.tabIndex = -1;
    heading.focus({ preventScroll: true });
    heading.scrollIntoView({ block: 'start' });
  }
</script>

<svelte:window onkeydown={dismiss} onclick={e => { if (open && !toggle.parentElement?.contains(e.target as Node)) open = false; }} />
<nav aria-label="Contents">
  <strong>Contents</strong>
  <button class="toggle" bind:this={toggle} aria-expanded={open} aria-controls="sections" onclick={() => open = !open}>
    Contents <span>{label(headings[active])}</span> <span aria-hidden="true">{open ? '▴' : '▾'}</span>
  </button>
  <div id="sections" class:open bind:this={list}>
    <button aria-current={active < 0 ? 'location' : undefined} onclick={() => jump()}>Introduction</button>
    {#each headings as heading, i (heading)}
      <button class:sub={heading.tagName > 'H2'} aria-current={active === i ? 'location' : undefined} onclick={() => jump(heading)}>{label(heading)}</button>
    {/each}
  </div>
</nav>

<style>
  nav { grid-column: 2; grid-row: 2; position: sticky; top: calc(var(--tap) + var(--g8)); align-self: start; min-width: 0; }
  strong { display: block; padding: var(--g3) var(--g5); }
  .toggle { display: none; }
  div { position: relative; max-height: calc(100dvh - 120px); overflow: auto; overscroll-behavior: contain; }
  button { word-break: keep-all; width: 100%; background: none; text-align: left; padding: var(--g3) var(--g5); line-height: 1.45; overflow-wrap: anywhere; }
  .sub { padding-left: var(--g10); color: var(--fg-muted); font-size: var(--fs-ui); }
  div button:not(.sub) { font-weight: 550; }
  div button[aria-current] { background: var(--on); color: var(--fg); font-weight: 650; }
  button:focus-visible { outline-offset: -2px; }
  @media (max-width: 899px) {
    nav { grid-column: 1; top: var(--tap); z-index: 1; background: var(--bg); border-bottom: 1px solid var(--line); }
    strong, div { display: none; }
    button { min-height: var(--tap); }
    .toggle { display: flex; gap: var(--g4); align-items: center; padding: 0; font-weight: 600; }
    .toggle span:first-child { flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-weight: 400; color: var(--fg-muted); }
    div.open { display: block; position: absolute; inset: 100% 0 auto; max-height: min(65dvh, 100dvh - 120px); background: var(--bg); box-shadow: var(--popover-shadow); }
  }
</style>
