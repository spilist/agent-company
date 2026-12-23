<script lang="ts">
  import { onMount } from 'svelte';
  import WikiArticle from './WikiArticle.svelte';
  import Notice from './Notice.svelte';
  import Rest from './Rest.svelte';
  import { covers } from './boardScope.ts';
  import ProposalRow from './ProposalRow.svelte';
  import { wikiAddress } from './wikiLinks.ts';
  import type { Thread, Workspace } from './workspace.ts';
  let { root, token, data, thread, download, disabled }: { root: string; token: string; data: Workspace; thread: Thread; download: (id: string, title: string) => Promise<void>; disabled: boolean } = $props();
  let oldDraft = $state('');
  const proposals = $derived(data.wiki.proposals.filter(p => p.thread === thread.id));
  const publications = $derived(data.wiki.publications.filter(p => p.thread === thread.id));
  const head = $derived(publications.find(p => p.head));
  const owed = $derived(data.wiki.owed.find(o => o.thread === thread.id));
  onMount(() => { try { oldDraft = JSON.parse(localStorage.getItem(`ac.workspace.wiki.${thread.id}`) ?? '{}').draft?.markdown ?? ''; } catch { /* @recovery Original local state is retained for recovery. */ } });
</script>
<section class="wiki" aria-label="Wiki conclusions">
  {#if owed}
    <article class="owed" aria-label="Wiki owed">
      <p class="status">{owed.label}</p>
      {#if owed.needs_new_proposal}<p>Propose the conclusion, then publish it. Publishing clears this.</p>{:else}<p>A current proposal waits for review and publication.</p>{/if}
    </article>
  {/if}
  {#if head}
    <WikiArticle {root} {data} id={head.id} {disabled} {download} />
  {:else if covers(data, thread.id)}<div class="empty"><h3>Knowledge grows from the conversation.</h3><p>No conclusion has been adopted here yet. Ask main to find existing knowledge or explain what this conversation changes.</p></div>{/if}
  {#if !head || head.html != null}<Rest {data} thread={thread.id} />{/if}
  {#each proposals.filter(p => !publications.some(pub => pub.proposal === p.id)) as proposal (proposal.id)}
    <ProposalRow {root} {token} {proposal} {data} />
  {/each}
  {#each publications.filter(p => p.state === 'pending') as pending (pending.id)}<Notice id="wiki-panel-warning" class="wiki-panel-warning">“{pending.title}” is awaiting reconciliation by its owner. The prepared attempt remains preserved.</Notice>{/each}
  {#if publications.some(p => !p.head && p.state !== 'pending')}<details><summary>Earlier publications</summary>{#each publications.filter(p => !p.head && p.state !== 'pending') as entry}<p>{#if entry.state === 'published'}<a data-sveltekit-reload data-reader href={wikiAddress(root, entry.id)}>{entry.title} ↗</a>{:else}<strong>{entry.title}</strong>{/if} · {entry.state} · file {entry.observation}</p>{#if entry.problem}<Notice id="wiki-panel-problem">{entry.problem}</Notice>{/if}<code>{entry.path}</code>{/each}</details>{/if}
  {#if oldDraft}<details><summary>Unsent draft from the earlier workspace</summary><p class="muted">Your text is retained. Continue the conversation to revise or adopt it.</p><pre>{oldDraft}</pre></details>{/if}
</section>
<style>
  h3 { font-size: var(--fs-read); font-weight: 700; line-height: 1.4; margin: var(--g4) 0 var(--g8); color: var(--fg); }.status { color: var(--fg-muted); font-size: var(--fs-meta); } :global(.wiki-panel-warning) { color: var(--need); font-size: var(--fs-ui); line-height: 1.6; }details { margin: var(--g9) 0; font-size: var(--fs-meta); }summary { cursor: pointer; line-height: 1.6; }code { display: block; font-size: var(--fs-tag); overflow-wrap: anywhere; margin: var(--g4) 0; }pre { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 400px; overflow: auto; }.empty p { font-size: var(--fs-body); line-height: 1.8; color: var(--dim); }
  .owed { border: 1px solid var(--line-strong); padding: var(--g3) var(--g5); margin: var(--g5) 0; }
</style>
