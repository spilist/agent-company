<script lang="ts">
  import type { Publication, Workspace } from './workspace.ts';
  import { wikiAddress } from './wikiLinks.ts';
  import { excerpt, unread } from './publicationReading.ts';

  let { data, root, links }: { data: Workspace; root: string; links: Workspace['links'] } = $props();
  const pages = $derived.by(() => {
    const addresses = new Set(links.map(link => root + link.page));
    return data.wiki.publications.filter(page => addresses.has(wikiAddress(root, page.id)))
      .sort((a, b) => (b.resolved_at ?? '').localeCompare(a.resolved_at ?? ''));
  });
  let revision = $state(0);
  const refresh = () => revision++;
  const limit = 5;
  const published = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short' });
</script>

<svelte:window onpageshow={refresh} onstorage={refresh} />
{#snippet row(page: Publication)}
  <a data-sveltekit-reload href={wikiAddress(root, page.id)} aria-label={page.title} aria-describedby={`info-${page.id} when-${page.id}`}>
    <strong>{page.title}</strong>
    <span class="description" id={`info-${page.id}`}>{excerpt(page)}</span>
    <span class="meta" id={`when-${page.id}`}>
      {#if page.resolved_at}<time datetime={page.resolved_at}>{published.format(new Date(page.resolved_at))}</time>{:else}Date unavailable{/if}
      {#key revision}{#if unread(root, data.actor, page)}<b title="Not opened in this browser">Unread</b>{/if}{/key}
      {#if !page.current || page.progress}<span>{page.status}</span>{/if}
    </span>
  </a>
{/snippet}

<section aria-label="Recently published">
  <h2>Recently published</h2>
  {#each pages.slice(0, limit) as page (page.id)}
    {@render row(page)}
  {:else}
    <p class="muted">No pages published yet.</p>
  {/each}
  {#if pages.length > limit}
    <details>
      <summary>Older publications</summary>
      {#each pages.slice(limit) as page (page.id)}{@render row(page)}{/each}
    </details>
  {/if}
</section>

<style>
  section { margin: var(--g8) 0 var(--g10); }
  h2 { font-size: var(--fs-ui); margin: 0; color: var(--fg-muted); }
  a { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--g1); padding: var(--g6) 0; border-bottom: 1px solid var(--line); text-decoration: none; color: var(--fg); }
  strong { font: 650 var(--fs-title)/1.4 var(--sans); overflow-wrap: anywhere; }
  a:is(:hover, :focus-visible) strong { text-decoration: underline; }
  .description { font: var(--fs-body)/1.5 var(--sans); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: var(--fg-muted); }
  .meta { display: flex; flex-wrap: wrap; gap: var(--g1) var(--g4); align-items: baseline; color: var(--fg-muted); font-size: var(--fs-ui); }
  b { color: var(--fg); background: var(--on); border-radius: var(--r-s); padding: 0 var(--g2); }
  summary { cursor: pointer; line-height: var(--tap); }
</style>
