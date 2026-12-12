<script lang="ts">
  import { onMount } from 'svelte';
  import ReviewEvidence from './ReviewEvidence.svelte';
  import { actorName, type Submit, type Thread, type Workspace } from './workspace.ts';
  let { data, thread, download, disabled, send, open }: { data: Workspace; thread: Thread; download: (id: string, title: string) => Promise<void>; disabled: boolean; send: Submit; open: (id: string) => void } = $props();
  let oldDraft = $state('');
  let reason = $state('');
  let follow = $state('');
  const proposals = $derived(data.wiki.proposals.filter(p => p.thread === thread.id));
  const publications = $derived(data.wiki.publications.filter(p => p.thread === thread.id));
  const head = $derived(publications.find(p => p.head));
  const owed = $derived(data.wiki.owed.find(o => o.thread === thread.id));
  const allDecisions = $derived(data.wiki.decisions_made);
  onMount(() => { try { oldDraft = JSON.parse(localStorage.getItem(`ac.workspace.wiki.${thread.id}`) ?? '{}').draft?.markdown ?? ''; } catch { /* @recovery Original local state is retained for recovery. */ } });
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
  function ask() {
    if (!follow.trim()) return;
    // A follow-up opens in a new thread so the adopted conclusion stays current; main files the question there.
    const body = `Wiki follow-up from proposal ${head?.proposal ?? proposals[0]?.id ?? thread.id}\n\n${follow}`;
    void send({ operation: 'discuss', target: thread.target, body });
  }
</script>
<section class="wiki" aria-label="Wiki conclusions">
  {#if owed}
    <article class="owed" aria-label="Wiki owed">
      <p class="status">{owed.label}</p>
      {#if owed.needs_new_proposal}<p>Propose the conclusion, then publish it. Publishing clears this.</p>{:else}<p>A current proposal waits for review and publication.</p>{/if}
      {#if !disabled}<form onsubmit={e => { e.preventDefault(); if (reason.trim()) void send({ operation: 'dismiss', thread: thread.id, reason: reason.trim() }); }}><label>No wiki needed<input type="text" bind:value={reason} placeholder="Reason" required maxlength="200" /></label><button type="submit">Dismiss</button></form>{/if}
    </article>
  {/if}
  {#if head}
    <article class="publication" aria-label="Published conclusion">
      <p class="status" class:warning={!head.current}>{head.status}{#if head.progress}{" · the accepted task settles it"}{/if}</p>
      <h3>{head.title}</h3>
      {#if head.html}
        {#key head.html}<div class="markdown" {@attach diagrams}>{@html head.html}</div>{/key}
      {:else}<p>The file no longer matches the reviewed conclusion.</p>{/if}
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
  {#if head?.raised.length}<section class="raised" aria-label="Follow-ups"><h3>Follow-ups from this wiki</h3><ul>{#each head.raised as raised}<li><button onclick={() => open(raised.thread)}>{raised.thread}</button></li>{/each}</ul></section>{/if}
  <section class="follow" aria-label="Ask from wiki">
    <label>Ask from this conclusion<textarea bind:value={follow} placeholder="New question for a fresh thread" rows="2"></textarea></label>
    <button disabled={disabled || !follow.trim()} onclick={ask}>Ask in a new thread</button>
    <p class="muted">Opens a new thread with a link to this wiki so this page stays current; main files the question there.</p>
  </section>
  <section class="decisions" aria-label="Decisions Made">
    <h3>Decisions Made</h3>
    {#if allDecisions.length}
      <ul>{#each allDecisions as decision}<li><button onclick={() => open(decision.thread)}>{decision.question} · {decision.thread}</button> · {actorName(data, null)}</li>{/each}</ul>
      <p class="muted">Each published page lists its own answers with source links; this list only names them.</p>
    {:else}<p class="muted">No answered decision yet.</p>{/if}
  </section>
  {#if oldDraft}<details><summary>Unsent draft from the earlier workspace</summary><p class="muted">Your text is retained. Continue the conversation to revise or adopt it.</p><pre>{oldDraft}</pre></details>{/if}
</section>
<style>
  h3 { font-size: var(--fs-read); font-weight: 700; line-height: 1.4; margin: var(--g4) 0 var(--g8); color: var(--fg); }.status { color: var(--fg-muted); font-size: var(--fs-meta); }.warning { color: var(--need); font-size: var(--fs-ui); line-height: 1.6; }.markdown { overflow-wrap: anywhere; font: var(--fs-read)/1.8 var(--sans); color: var(--prose); }.markdown :global(pre) { white-space: pre-wrap; }.markdown :global(table) { display: block; overflow-x: auto; }details { margin: var(--g9) 0; font-size: var(--fs-meta); }summary { cursor: pointer; line-height: 1.6; }code { display: block; font-size: var(--fs-tag); overflow-wrap: anywhere; margin: var(--g4) 0; }pre { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 400px; overflow: auto; }.proposal { border-top: 1px solid var(--line); padding-top: var(--g8); }.empty p { font-size: var(--fs-body); line-height: 1.8; color: var(--dim); }button { margin-top: var(--g8); font-size: var(--fs-meta); }
  .owed { border: 1px solid var(--line-strong); padding: var(--g3) var(--g5); margin: var(--g5) 0; }form { display: flex; gap: var(--g3); flex-wrap: wrap; align-items: end; }label { display: grid; gap: var(--g1); flex: 1; min-width: var(--width-wiki); font-size: var(--fs-ui); }textarea, input { min-height: var(--tap); }
</style>
