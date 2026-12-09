<script lang="ts">
  import { onMount } from 'svelte';
  import ReviewEvidence from './ReviewEvidence.svelte';
  import type { Thread, Workspace } from './workspace.ts';
  let { data, thread, download, disabled }: { data: Workspace; thread: Thread; download: (id: string, title: string) => Promise<void>; disabled: boolean } = $props();
  let oldDraft = $state('');
  const proposals = $derived(data.wiki.proposals.filter(p => p.thread === thread.id));
  const publications = $derived(data.wiki.publications.filter(p => p.thread === thread.id));
  const head = $derived(publications.find(p => p.head));
  onMount(() => { try { oldDraft = JSON.parse(localStorage.getItem(`ac.workspace.wiki.${thread.id}`) ?? '{}').draft?.markdown ?? ''; } catch { /* @recovery Original local state is retained for recovery. */ } });
</script>
<section class="wiki" aria-label="Wiki conclusions">
  {#if head}
    <article class="publication" aria-label="Published conclusion">
      <p class="status" class:warning={!head.current}>{head.status}{#if head.progress}{" · the accepted task settles it"}{/if}</p>
      <h3>{head.title}</h3>
      {#if head.html}<div class="markdown">{@html head.html}</div>{:else}<p>The file no longer matches the reviewed conclusion.</p>{/if}
      {#if head.problem}<p role="alert">{head.problem}</p>{/if}
      <details><summary>Adoption evidence</summary><p>Published by {head.publisher} · {head.basis ? `covers ${head.basis.coverage.count} messages` : 'Coverage unknown'}</p><p>Original authority: {head.authority?.kind ?? 'Legacy record'} {head.authority?.id ?? ''}</p><code>{head.path}</code><code>{head.digest}</code><ReviewEvidence proposal={proposals.find(p => p.id === head.proposal)} /></details>
      <button disabled={disabled || head.observation !== 'matching'} onclick={() => void download(head.id, head.title)}>Download Markdown ↗</button>
    </article>
  {:else}<div class="empty"><h3>Knowledge grows from the conversation.</h3><p>No conclusion has been adopted here yet. Ask main to find existing knowledge or explain what this conversation changes.</p></div>{/if}
  {#each proposals.filter(p => !publications.some(pub => pub.proposal === p.id)) as proposal (proposal.id)}
    <details class="proposal"><summary>{proposal.title} · {proposal.status}</summary><div class="markdown">{@html proposal.html}</div><ReviewEvidence {proposal} /><details><summary>Exact Markdown & provenance</summary><pre>{proposal.content}</pre><code>{proposal.digest}</code></details></details>
  {/each}
  {#each publications.filter(p => p.state === 'pending') as pending (pending.id)}<p class="warning">“{pending.title}” is awaiting reconciliation by its owner. The prepared attempt remains preserved.</p>{/each}
  {#if publications.some(p => !p.head && p.state !== 'pending')}<details><summary>Earlier publications</summary>{#each publications.filter(p => !p.head && p.state !== 'pending') as entry}<p><strong>{entry.title}</strong> · {entry.state} · file {entry.observation}</p>{#if entry.problem}<p>{entry.problem}</p>{/if}<code>{entry.path}</code>{/each}</details>{/if}
  {#if oldDraft}<details><summary>Unsent draft from the earlier workspace</summary><p class="muted">Your text is retained. Continue the conversation to revise or adopt it.</p><pre>{oldDraft}</pre></details>{/if}
</section>
<style>
  h3 { font-size: var(--fs-read); font-weight: 700; line-height: 1.4; margin: 10px 0 18px; color: var(--fg); }.status { color: var(--fg-muted); font-size: var(--fs-meta); }.warning { color: var(--need); font-size: var(--fs-ui); line-height: 1.6; }.markdown { overflow-wrap: anywhere; font: var(--fs-read)/1.8 var(--sans); color: var(--prose); }.markdown :global(pre) { white-space: pre-wrap; }.markdown :global(table) { display: block; overflow-x: auto; }details { margin: 22px 0; font-size: var(--fs-meta); }summary { cursor: pointer; line-height: 1.6; }code { display: block; font-size: var(--fs-tag); overflow-wrap: anywhere; margin: 9px 0; }pre { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 400px; overflow: auto; }.proposal { border-top: 1px solid var(--line); padding-top: 18px; }.empty p { font-size: var(--fs-body); line-height: 1.8; color: var(--dim); }button { margin-top: 20px; font-size: var(--fs-meta); }
</style>
