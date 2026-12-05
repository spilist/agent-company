<script lang="ts">
  import { onMount } from 'svelte';
  import ReviewEvidence from './ReviewEvidence.svelte';
  import { can, type KnowledgeBasis, type Critique, type Thread, type Workspace, type Submit } from './workspace.ts';
  let { data, thread, title, eligible = true, send, download, disabled }: { data: Workspace; thread: Thread; title: string; eligible?: boolean; send: Submit; download: (id: string, title: string) => Promise<void>; disabled: boolean } = $props();
  let draft = $state<{ basis: KnowledgeBasis; title: string; markdown: string; critique: Critique } | null>(null);
  let reviewId = $state<string | null>(null);
  let loaded = $state(false);
  const proposals = $derived(data.wiki.proposals.filter(p => p.thread === thread.id));
  const review = $derived(proposals.find(p => p.id === reviewId) ?? null);
  const publications = $derived(data.wiki.publications.filter(p => p.thread === thread.id));
  const head = $derived(publications.find(p => p.head));
  const available = $derived(proposals.filter(p => !publications.some(pub => pub.proposal === p.id)));
  const staleDraft = $derived(!!draft && (!eligible || JSON.stringify(thread.basis) !== JSON.stringify(draft.basis)));
  const staleReview = $derived(!!review && (!proposals.find(p => p.id === review?.id)?.current || publications.some(p => p.proposal === review?.id)));
  onMount(() => {
    try { const saved = JSON.parse(localStorage.getItem(`ac.workspace.wiki.${thread.id}`) ?? '{}'); draft = saved.draft ?? null; reviewId = saved.reviewId ?? saved.review?.id ?? null; }
    catch { /* @recovery Retain the authoritative proposals when a local draft cannot be decoded. */ }
    loaded = true;
  });
  $effect(() => { if (reviewId && publications.some(p => p.proposal === reviewId && p.state === 'published')) reviewId = null; });
  $effect(() => { if (loaded) localStorage.setItem(`ac.workspace.wiki.${thread.id}`, JSON.stringify({ draft, reviewId })); });
  async function propose() {
    if (draft && await send({ operation: 'propose', thread: thread.id, ...draft })) draft = null;
  }
  async function publish() {
    if (review && await send({ operation: 'publish', thread: thread.id, proposal: review.id, digest: review.digest })) reviewId = null;
  }
</script>

<section class="wiki" aria-label="Wiki conclusions">
  <div class="heading"><h3>Wiki conclusions</h3>{#if eligible && !draft}<button disabled={disabled} onclick={() => draft = { basis: structuredClone($state.snapshot(thread.basis)), title: title.slice(0,160), markdown: '', critique: { required: 0, reason: '', exception: null } }}>Draft conclusion</button>{/if}</div>
  {#if head}
    <article class="publication" aria-label="Published conclusion">
      <div class="heading"><h4>{head.title}</h4><span class:warning={!head.current}>{head.current ? 'Current · verified' : head.observation !== 'matching' ? `File ${head.observation} · unverified` : head.basis ? 'Outdated · input or evidence changed' : 'Historical · coverage unknown'}</span></div>
      {#if head.html}<div class="markdown">{@html head.html}</div>{:else}<p>The file no longer matches the reviewed conclusion. Inspect the file before using it as knowledge.</p>{/if}
      {#if head.problem}<p role="alert">{head.problem}</p>{/if}
      <details><summary>Source & provenance</summary><p>Published by {head.publisher} · {head.basis ? `covers ${head.basis.coverage.count} messages through ${head.basis.coverage.last_message ?? 'an empty prefix'}` : 'Legacy conversation coverage is unknown'}</p>{#if head.basis?.task}<p>Report: <code>{head.basis.task.report}</code></p>{/if}<p>Authority: {head.authority?.kind ?? 'Legacy record'} {head.authority?.id ?? ''}</p><p><code>{head.path}</code></p><p><code>{head.digest}</code></p></details>
      <ReviewEvidence proposal={proposals.find(p => p.id === head.proposal)} />
      <button disabled={disabled || head.observation !== 'matching'} onclick={() => void download(head.id, head.title)}>Download Markdown</button>
    </article>
  {:else}<p class="muted">A conversation can produce a Markdown conclusion. Publication records the messages considered and the adoption decision.</p>{/if}
  {#if draft}
    <form class="draft" onsubmit={event => { event.preventDefault(); void propose(); }}>
      <h4>Draft a conclusion</h4>
      {#if staleDraft}<p role="alert">The conversation, work or published conclusion changed. Keep your text, then start a new draft against the current result.</p>{/if}
      <label>Wiki title<input bind:value={draft.title} maxlength="160" required /></label>
      <label>Conclusion in Markdown<textarea bind:value={draft.markdown} rows="8" maxlength="65536" required placeholder="Explain the conclusion, its basis, and when it should be reconsidered."></textarea></label>
      <label>Independent critique<select bind:value={draft.critique.required}><option value={0}>Not selected · routine conclusion</option><option value={2}>Two independent perspectives</option><option value={1}>One perspective · explicit exception</option></select></label>
      <label>Why this review scope?<textarea bind:value={draft.critique.reason} required rows="2"></textarea></label>
      {#if draft.critique.required === 1}<label>Why can a second perspective not supply independent evidence?<textarea bind:value={draft.critique.exception} required rows="2"></textarea></label>{/if}
      <p class="muted">This proposal considers all {draft.basis.coverage.count} messages in the observed prefix. Explain unresolved questions and rejected suggestions in the conclusion.</p>
      <div class="actions"><button disabled={disabled || staleDraft}>Save proposal</button><button type="button" onclick={() => draft = null}>Close draft</button></div>
    </form>
  {/if}
  {#each available as proposal (proposal.id)}
    <div class="proposal"><div><strong>{proposal.title}</strong><p class="muted">Proposed by {proposal.actor} · {proposal.current ? proposal.review_ready ? 'Ready for adoption' : 'Independent critique incomplete' : 'Historical proposal'}</p></div><button disabled={disabled} onclick={() => reviewId = proposal.id}>Review conclusion</button></div>
  {/each}
  {#if review}
    <section class="review" aria-label="Conclusion review">
      <h4>{review.title}</h4><div class="markdown">{@html review.html}</div>
      <ReviewEvidence proposal={review} />
      <details><summary>Exact Markdown & provenance</summary><pre>{review.content}</pre><code>{review.digest}</code></details>
      {#if staleReview}<p role="alert">This proposal is no longer current or has already entered publication. Read the current work before publishing.</p>{/if}
      <div class="actions"><button class="primary" disabled={disabled || staleReview || !review.review_ready || !can(data, 'publish', thread) || publications.some(p => p.state === 'pending')} onclick={() => void publish()}>Publish conclusion</button><button onclick={() => reviewId = null}>Close conclusion review</button></div>
    </section>
  {/if}
  {#each publications.filter(p => p.state === 'pending') as pending (pending.id)}
    <div class="pending"><p>Publication of <strong>{pending.title}</strong> is awaiting recovery.</p><button disabled={disabled || data.actor !== pending.publisher} onclick={() => void send({ operation: 'publish', thread: thread.id, proposal: pending.proposal, digest: pending.digest }, pending.id)}>Recover publication</button></div>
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
