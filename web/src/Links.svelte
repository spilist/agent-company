<script lang="ts">
  import { addressOf, fileLink, type Workspace } from './workspace.ts';
  let { data, root, zoom }: { data: Workspace; root: string; zoom: (key: string) => void } = $props();
  const groups = $derived.by(() => {
    const found = new Map<string, Workspace['links']>();
    for (const link of data.links ?? []) found.set(link.group, [...found.get(link.group) ?? [], link]);
    return [...found];
  });
  const href = (link: Workspace['links'][number]) => link.board ? addressOf(root, link.board) : link.page ? root + link.page : link.path ? fileLink(data, link.path, location.href) : undefined;
  const inside = (e: MouseEvent, link: Workspace['links'][number]) => { if (!link.board || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); zoom(link.board); };
</script>
<section class="links" aria-label="Main links">
  <h1>Main links</h1>
  {#if data.repository}<p class="muted">Every address worth keeping, listed from the boards, the repository's documents and the wiki as they appear.</p>
  {:else}<p class="muted">No repository is known to this server, so its documents are not listed; AC_REPOSITORY names one.</p>{/if}
  {#if data.overlord}<h2>Terminals</h2><p class="item"><a href={data.overlord}>Overlord</a><span>The terminal of every session</span></p>{/if}
  {#each groups as [group, links] (group)}
    <h2>{group}</h2>
    {#each links as link (link.group + (link.board ?? link.page ?? link.path ?? link.title))}
      {@const target = href(link)}
      <p class="item">{#if target}<a href={target} onclick={e => inside(e, link)}>{link.title}</a>{:else}<span class="plain">{link.title}</span>{/if}<span>{link.text}</span></p>
    {/each}
  {/each}
</section>
<style>
  .links { max-width: 900px; padding-bottom: 24px; }
  h1 { font-size: var(--fs-title); margin: 4px 0; }
  h2 { margin: 18px 0 4px; font-size: var(--fs-read); letter-spacing: .03em; border-bottom: 1px solid var(--line); padding-bottom: 2px; }
  .item { display: grid; grid-template-columns: minmax(140px, 280px) 1fr; gap: 2px 14px; margin: 0; padding: 3px 0; overflow-wrap: anywhere; }
  .item span { color: var(--dim); font-size: var(--fs-ui); }
  .plain { font-weight: 700; color: var(--fg) !important; font-size: inherit !important; }
  @media (max-width: 650px) { .item { grid-template-columns: 1fr; } }
</style>
