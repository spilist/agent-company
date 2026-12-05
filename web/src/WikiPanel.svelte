<script lang="ts">
  import { onMount } from 'svelte';
  import type { Basis, Task } from './journal.ts';
  import { basis, type Workspace, type Proposal, type Submit } from './workspace.ts';
  let { data, task, send, download, disabled }: { data: Workspace; task: Task; send: Submit; download: (id: string, title: string) => Promise<void>; disabled: boolean } = $props();
  let draft = $state<{ expected: Basis; report: string; previous: string | null; title: string; markdown: string } | null>(null);
  let review = $state<Proposal | null>(null);
  let loaded = $state(false);
  const proposals = $derived(data.wiki.proposals.filter(p => p.task === task.id));
  const publications = $derived(data.wiki.publications.filter(p => p.task === task.id));
  const head = $derived(publications.find(p => p.head));
  const available = $derived(proposals.filter(p => !publications.some(pub => pub.proposal === p.id)));
  const staleDraft = $derived(!!draft && (task.state.phase !== 'accepted' || task.latest_report !== draft.report || JSON.stringify(basis(task)) !== JSON.stringify(draft.expected) || (head?.id ?? null) !== draft.previous));
  const staleReview = $derived(!!review && (!proposals.find(p => p.id === review?.id)?.current || publications.some(p => p.proposal === review?.id)));
  onMount(() => {
    try { const saved = JSON.parse(localStorage.getItem(`ac.workspace.wiki.${task.id}`) ?? '{}'); draft = saved.draft ?? null; review = saved.review ?? null; }
    catch { /* @recovery Retain the authoritative proposals when a local draft cannot be decoded. */ }
    loaded = true;
  });
  $effect(() => { if (review && publications.some(p => p.proposal === review?.id && p.state === 'published')) review = null; });
  $effect(() => { if (loaded) localStorage.setItem(`ac.workspace.wiki.${task.id}`, JSON.stringify({ draft, review })); });
  async function propose() {
    if (draft && await send({ operation: 'propose', task: task.id, ...draft })) draft = null;
  }
  async function publish() {
    if (review && await send({ operation: 'publish', task: task.id, expected: review.expected, proposal: review.id })) review = null;
  }
</script>

<section class="wiki" aria-label="Wiki conclusions">
  <div class="heading"><h3>Wiki conclusions</h3>{#if task.state.phase === 'accepted' && !draft}<button disabled={disabled} onclick={() => draft = { expected: basis(task), report: task.latest_report!, previous: head?.id ?? null, title: task.revisions.at(-1)!.title.slice(0,160), markdown: '' }}>Draft conclusion</button>{/if}</div>
  {#if head}
    <article class="publication" aria-label="Published conclusion">
      <div class="heading"><h4>{head.title}</h4><span class:warning={!head.current}>{head.current ? 'Current · verified' : head.observation !== 'matching' ? `File ${head.observation} · unverified` : 'Historical · work reopened'}</span></div>
      {#if head.html}<div class="markdown">{@html head.html}</div>{:else}<p>The file no longer matches the reviewed conclusion. Inspect the file before using it as knowledge.</p>{/if}
      {#if head.problem}<p role="alert">{head.problem}</p>{/if}
      <details><summary>Source & provenance</summary><p>Published by {head.publisher} · requirements revision {head.expected.revision}</p><p>Report: <code>{head.report}</code></p><p><code>{head.path}</code></p><p><code>{head.digest}</code></p></details>
      <button disabled={disabled || head.observation !== 'matching'} onclick={() => void download(head.id, head.title)}>Download Markdown</button>
    </article>
  {:else}<p class="muted">Accepted work can become a reviewed Markdown conclusion. Publication requires a separate decision.</p>{/if}
  {#if draft}
    <form class="draft" onsubmit={event => { event.preventDefault(); void propose(); }}>
      <h4>Draft a conclusion</h4>
      {#if staleDraft}<p role="alert">The work or published conclusion changed. Keep your text, then start a new draft against the current result.</p>{/if}
      <label>Wiki title<input bind:value={draft.title} maxlength="160" required /></label>
      <label>Conclusion in Markdown<textarea bind:value={draft.markdown} rows="8" maxlength="65536" required placeholder="Explain the conclusion, its basis, and when it should be reconsidered."></textarea></label>
      <div class="actions"><button disabled={disabled || staleDraft}>Save proposal</button><button type="button" onclick={() => draft = null}>Close draft</button></div>
    </form>
  {/if}
  {#each available as proposal (proposal.id)}
    <div class="proposal"><div><strong>{proposal.title}</strong><p class="muted">Proposed by {proposal.actor} · {proposal.current ? 'Ready for review' : 'Historical proposal'}</p></div><button disabled={disabled} onclick={() => review = structuredClone($state.snapshot(proposal))}>Review conclusion</button></div>
  {/each}
  {#if review}
    <section class="review" aria-label="Conclusion review">
      <h4>{review.title}</h4><div class="markdown">{@html review.html}</div>
      <details><summary>Exact Markdown & provenance</summary><pre>{review.content}</pre><code>{review.digest}</code></details>
      {#if staleReview}<p role="alert">This proposal is no longer current or has already entered publication. Read the current work before publishing.</p>{/if}
      <div class="actions"><button class="primary" disabled={disabled || staleReview || publications.some(p => p.state === 'pending')} onclick={() => void publish()}>Publish conclusion</button><button onclick={() => review = null}>Close conclusion review</button></div>
    </section>
  {/if}
  {#each publications.filter(p => p.state === 'pending') as pending (pending.id)}
    <div class="pending"><p>Publication of <strong>{pending.title}</strong> is awaiting recovery.</p><button disabled={disabled} onclick={() => void send({ operation: 'publish', task: task.id, expected: pending.expected, proposal: pending.proposal }, pending.id)}>Recover publication</button></div>
  {/each}
  {#if publications.some(p => !p.head && p.state !== 'pending')}
    <details><summary>Earlier publications</summary>{#each publications.filter(p => !p.head && p.state !== 'pending') as entry}<p><strong>{entry.title}</strong> · {entry.state} · file {entry.observation}</p>{#if entry.problem}<p>{entry.problem}</p>{/if}<code>{entry.path}</code>{/each}</details>
  {/if}
</section>

<style>
  .wiki { border-top: 1px solid #dce2d8; margin-top: 28px; padding-top: 18px; }
  .heading, .proposal, .actions { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; }
  .actions { justify-content: flex-start; margin-top: 15px; }
  h4 { margin: 0; font-size: 1rem; overflow-wrap: anywhere; }
  .publication, .review, .draft, .pending { margin: 16px 0; padding: 18px; border: 1px solid #d7e0ce; border-radius: 7px; background: #f3f5ef; }
  .review { background: #fcf4e3; border-color: #e7d7b5; }
  .publication .heading span { font-size: .72rem; color: #3b6245; }
  .publication .heading .warning { color: #8b631b; }
  .proposal { padding: 16px 0; border-top: 1px solid #e2e5dc; }
  .proposal p { margin: 7px 0 0; }
  details { margin: 16px 0; font-size: .8rem; }
  summary { cursor: pointer; font-weight: 600; }
  pre { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 360px; overflow: auto; }
  code { overflow-wrap: anywhere; font-size: .73rem; }
  .markdown { overflow-wrap: anywhere; font-size: .9rem; line-height: 1.65; }
  .markdown :global(pre) { white-space: pre-wrap; }
  .markdown :global(table) { display: block; overflow-x: auto; }
  .markdown :global(a) { color: #365f42; }
</style>
