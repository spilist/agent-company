<script lang="ts">
  import Notice from './Notice.svelte';
  import type { Publication, Workspace } from './workspace.ts';
  import { wikiAddress } from './wikiLinks.ts';
  import { excerpt, publicationLabel } from './publicationReading.ts';
  import { wantShownPages } from './wants.svelte.ts';

  let { data, root, links }: { data: Workspace; root: string; links: Workspace['links'] } = $props();
  const drawn = wantShownPages(() => data);
  const pages = $derived.by(() => {
    const addresses = new Set(links.map(link => root + link.page));
    return data.wiki.publications.filter(page => addresses.has(wikiAddress(root, page.id)))
      .sort((a, b) => (b.resolved_at ?? '').localeCompare(a.resolved_at ?? ''));
  });
  const current = $derived(pages.filter(page => page.current));
  const archive = $derived(pages.filter(page => !page.current));
  const published = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short' });
</script>

{#snippet row(page: Publication, latest = false)}
  <a {@attach drawn(page.id)} data-sveltekit-reload data-reader href={wikiAddress(root, page.id)} aria-label={page.title} aria-describedby={`info-${page.id} when-${page.id}`}>
    <strong>{page.title}</strong>
    <span class="description" id={`info-${page.id}`}>{excerpt(page)}</span>
    <span class="meta" id={`when-${page.id}`}>
      {#if page.resolved_at}<time datetime={page.resolved_at}>{published.format(new Date(page.resolved_at))}</time>{:else}<Notice id="publication-date-unavailable" tag="span">Date unavailable</Notice>{/if}
      {#if latest && page.observation === 'matching' && page.html != null && !data.read_publications?.includes(page.id)}
        <b>Unread</b>
      {/if}
      {#if !page.current || page.progress}<span>{publicationLabel(page)}</span>{/if}
    </span>
  </a>
{/snippet}

<section aria-label="Recently published">
  <h2>Recently published</h2>
  {#if current.length}
    {@render row(current[0], true)}
  {:else}
    <p class="muted">{archive.length ? 'No current publications.' : 'No pages published yet.'}</p>
  {/if}
  {#if current.length > 1}
    <details>
      <summary>Earlier publications</summary>
      {#each current.slice(1) as page (page.id)}{@render row(page)}{/each}
    </details>
  {/if}
  {#if archive.length}
    <details>
      <summary>Archive</summary>
      {#each archive as page (page.id)}{@render row(page)}{/each}
    </details>
  {/if}
</section>

<style>
  section { margin: var(--g1) 0 var(--g4); }
  h2 { font-size: var(--fs-ui); margin: 0; color: var(--fg-muted); }
  a { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--g1); padding: var(--g6) 0; border-bottom: 1px solid var(--line); text-decoration: none; color: var(--fg); }
  strong { word-break: keep-all; font: 650 var(--fs-title)/1.4 var(--sans); overflow-wrap: anywhere; }
  a strong { text-decoration: underline; text-underline-offset: .18em; text-decoration-thickness: 1px; }
  .description { font: var(--fs-body)/1.5 var(--sans); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--fg-muted); }
  .meta { display: flex; flex-wrap: wrap; gap: var(--g1) var(--g4); align-items: baseline; color: var(--fg-muted); font-size: var(--fs-ui); }
  b { color: var(--fg); background: var(--on); border-radius: var(--r-s); padding: 0 var(--g2); }
  details { border-bottom: 1px solid var(--line); }
  details strong { font-size: var(--fs-body); }
  summary { font-weight: 600; cursor: pointer; line-height: var(--tap); }
</style>
