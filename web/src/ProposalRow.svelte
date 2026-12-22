<script lang="ts">
  import ReviewEvidence from './ReviewEvidence.svelte';
  import Notice from './Notice.svelte';
  import Rest from './Rest.svelte';
  import type { Proposal, Workspace } from './workspace.ts';
  let { root, token, proposal, data }: { root: string; token: string; proposal: Proposal; data: Workspace } = $props();
  let open = $state(false), retry = $state(0);
  let loaded = $state<{ id: string; thread: string; digest: string; content: string; html: string } | null>(null);
  let error = $state(false), loading = $state(false);
  const body = $derived(loaded?.id === proposal.id && loaded.thread === proposal.thread && loaded.digest === proposal.digest ? loaded : null);
  const identity = $derived(JSON.stringify([proposal.id, proposal.thread, proposal.digest, !!proposal.content_omitted, !!proposal.html_omitted]));
  $effect(() => {
    const [id, thread, digest, content_omitted, html_omitted] = JSON.parse(identity) as [string, string, string, boolean, boolean];
    const attempt = retry;
    if (!open || (!content_omitted && !html_omitted)) return;
    const controller = new AbortController();
    error = false; loading = true;
    void fetch(`${root.replace(/\/$/, '')}/api/proposals/${encodeURIComponent(id)}`, {
      headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.any([controller.signal, AbortSignal.timeout(10000)])
    }).then(async response => {
      if (!response.ok) throw new Error('Proposal unavailable');
      const value = await response.json();
      if (!controller.signal.aborted && value.id === id && value.thread === thread && value.digest === digest && typeof value.content === 'string' && typeof value.html === 'string') loaded = value;
      else if (!controller.signal.aborted) error = true;
    }).catch(() => { if (!controller.signal.aborted) error = true; }).finally(() => { if (!controller.signal.aborted) loading = false; });
    void attempt;
    return () => controller.abort();
  });
</script>
<details class="proposal" bind:open>
  <summary>{proposal.title} · {proposal.status}</summary>
  {#if loading && !body}<p>Loading proposal…</p>{/if}
  {#if error && !body}<Notice id="proposal-load-error">Could not load the proposal. <button onclick={() => retry++}>Retry</button></Notice>{/if}
  {#if proposal.reviews}
  <div class="markdown">{@html body?.html ?? proposal.html ?? ''}</div>
  <ReviewEvidence {proposal} {data} />
  <details><summary>Exact Markdown & provenance</summary><pre>{body?.content ?? proposal.content ?? ''}</pre><code>{proposal.digest}</code></details>
  {:else}<Rest {data} thread={proposal.thread} />{/if}
</details>
<style>
  .proposal { border-top: 1px solid var(--line); padding-top: var(--g8); }
  details { margin: var(--g9) 0; font-size: var(--fs-meta); } summary { cursor: pointer; line-height: 1.6; }
  .markdown { overflow-wrap: anywhere; font: var(--fs-read)/1.8 var(--sans); color: var(--prose); }
  .markdown :global(pre) { white-space: pre-wrap; } .markdown :global(table) { display: block; overflow-x: auto; }
  pre { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 400px; overflow: auto; }
  code { display: block; font-size: var(--fs-tag); overflow-wrap: anywhere; margin: var(--g4) 0; }
</style>
