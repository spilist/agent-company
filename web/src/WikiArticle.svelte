<script lang="ts">
  import { onMount } from 'svelte';
  import WikiContents from './WikiContents.svelte';
  import { publicationLabel } from './publicationReading.ts';
  import ReviewEvidence from './ReviewEvidence.svelte';
  import { conversation, publication, wikiAddress } from './wikiLinks.ts';
  import type { Workspace } from './workspace.ts';
  let { root, data, id, download, disabled, full = false }: {
    root: string; data: Workspace; id: string; download: (id: string, title: string) => Promise<void>; disabled: boolean; full?: boolean;
  } = $props();
  const page = $derived(publication(data, id));
  const title = $derived(page?.title);
  const sourceThread = $derived(page && conversation(data, root, page.thread));
  let fromLinks = $state(false);
  let headings = $state.raw<HTMLElement[]>([]);
  onMount(() => {
    if (!full) return;
    const url = new URL(location.href);
    if (url.searchParams.get('from') === 'links') {
      url.searchParams.delete('from');
      history.replaceState({ ...history.state, fromLinks: true }, '', url);
    }
    fromLinks = history.state?.fromLinks === true;
  });

  function outline(article: HTMLElement) {
    if (!full) return;
    const sections = Array.from(article.querySelectorAll<HTMLElement>('h1, h2, h3, h4, h5, h6')).filter(h => h.textContent?.trim());
    const first = sections[0];
    if (first?.tagName === 'H1' && first.textContent?.trim() === title) {
      first.hidden = true;
      sections.shift();
    }
    headings = sections;
    return () => { headings = []; };
  }

  function diagrams(article: HTMLElement) {
    const blocks = article.querySelectorAll('pre > code.language-mermaid:only-child');
    if (!blocks.length) return;
    const controller = new AbortController();
    const { signal } = controller;
    const renderer = import('./wikiDiagram');
    for (const code of blocks) {
      const pre = code.parentElement!;
      void renderer.then(({ draw }) => draw(pre, signal)).catch(() => {
        if (!signal.aborted) pre.prepend('Could not draw this diagram. Showing the source.\n');
      });
    }
    return () => controller.abort();
  }
</script>
<div class:board-stack={full} class:reader={full} class:outlined={headings.length > 1}>
  {#if full}
    <nav aria-label="Wiki navigation">
      <a data-sveltekit-reload href={fromLinks ? root + '?links' : root}>← {fromLinks ? 'Links' : 'Boards'}</a>
      {#if sourceThread}<a data-sveltekit-reload href={sourceThread.href}>Conversation ↗</a>{/if}
    </nav>
    {#if headings.length > 1}<WikiContents {headings} />{/if}
  {/if}
  {#if page}
    <article class="publication" aria-label="Published conclusion">
      {#if full && page.head}
        {#if !page.current || page.progress}<p class="status" class:warning={!page.current}>{publicationLabel(page)}</p>{/if}
      {:else}
        <p class="status" class:warning={!page.current}>{#if !page.head}Earlier publication · {/if}{page.status}{#if page.progress}{" · the accepted task settles it"}{/if}</p>
      {/if}
      {#if full}<h1>{page.title}</h1>{:else}<h3><a data-sveltekit-reload href={wikiAddress(root, page.id)}>{page.title} ↗</a></h3>{/if}
      {#if page.observation === 'matching' && page.html != null}
        {#key page.html}<div class="markdown" {@attach outline} {@attach diagrams}>{@html page.html}</div>{/key}
        {#if page.decisions.length}
          <section aria-label="Decisions Made">
            <h2>Decisions Made</h2>
            {#each page.decisions as decision (decision.question)}
              {@const source = conversation(data, root, decision.thread, decision.question)}
              <div class="answer">
                <strong>{#if source}<a data-sveltekit-reload href={source.href}>{decision.question_body}</a>{:else}{decision.question_body}{/if}</strong>
                <p>{decision.answer_body}</p>
              </div>
            {/each}
          </section>
        {/if}
      {:else}<p>The file no longer matches the reviewed conclusion.</p>{/if}
      {#if page.problem}<p role="alert">{page.problem}</p>{/if}
      <details><summary>Adoption evidence</summary>{#if full && page.head}<p>{page.status}</p>{/if}<p>Published by {page.publisher} · {page.basis ? `covers ${page.basis.coverage.count} messages` : 'Coverage unknown'}</p><p>Original authority: {page.authority?.kind ?? 'Legacy record'} {page.authority?.id ?? ''}</p><code>{page.path}</code><code>{page.digest}</code><ReviewEvidence proposal={data.wiki.proposals.find(p => p.id === page.proposal)} /></details>
      <button disabled={disabled || page.observation !== 'matching'} onclick={() => void download(page.id, page.title)}>Download Markdown ↗</button>
    </article>
  {:else}
    <p role="status">Published page not found.</p>
  {/if}
</div>
<style>
  .reader { display: grid; grid-template-columns: minmax(0, 1fr); max-width: var(--width-reading); margin: 0 auto; padding-top: 0; }
  .reader :global(:is(h1, h2, h3, h4, h5, h6)) { word-break: keep-all; text-wrap: balance; }
  .reader article { min-width: 0; grid-column: 1; padding-top: var(--g5); }
  .reader :global(.markdown :is(h1, h2, h3, h4, h5, h6)) { scroll-margin-top: calc(2 * var(--tap) + var(--g7)); }
  @media (min-width: 900px) {
    .outlined { grid-template-columns: minmax(0, 1fr) var(--width-outline); max-width: var(--width-reader); column-gap: var(--g12); }
    .reader :global(.markdown :is(h1, h2, h3, h4, h5, h6)) { scroll-margin-top: calc(var(--tap) + var(--g7)); }
  }
  nav { display: flex; grid-column: 1 / -1; justify-content: space-between; position: sticky; top: 0; z-index: 2; background: var(--bg); box-shadow: inset 0 -1px var(--line); }
  nav a { display: flex; align-items: center; min-height: var(--tap); }
  article { overflow-wrap: anywhere; }
  h1, h2, h3 { font-size: var(--fs-title); line-height: 1.4; margin: var(--g4) 0 var(--g8); }
  h1 { font-size: calc(var(--fs-read) * 1.6); }
  h3 { font-size: var(--fs-read); }
  .status { color: var(--fg-muted); font-size: var(--fs-meta); }
  .warning { color: var(--need); }
  .markdown, .answer { font: var(--fs-read)/1.8 var(--sans); color: var(--prose); }
  .markdown :global(pre) { white-space: pre-wrap; }
  .markdown :global(table) { display: block; overflow-x: auto; border-collapse: collapse; }
  .markdown :global(:is(td, th)) { padding: var(--g2) var(--g3); border: 1px solid var(--line-strong); text-align: left; }
  .markdown :global(:is(h2, h3)) { margin-top: var(--g10); line-height: 1.4; }
  .answer { white-space: pre-wrap; border-top: 1px solid var(--line); padding-top: var(--g5); }
  details { margin: var(--g9) 0; font-size: var(--fs-meta); }
  summary { cursor: pointer; line-height: 1.6; }
  code { display: block; font-size: var(--fs-tag); margin: var(--g4) 0; }
  button { min-height: var(--tap); }
</style>
