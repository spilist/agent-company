<script lang="ts">
  import { actorName, type Thread, type Workspace } from './workspace.ts';
  let { data, thread }: { data: Workspace; thread: Thread } = $props();
  const task = $derived(thread.target.kind === 'task' ? thread.target.id : null);
  const sources = $derived((data.work_sources ?? []).filter(s => task !== null && s.task === task));
  const unknown = $derived(sources.filter(s => s.state === 'unknown'));
  const pending = $derived(sources.flatMap(s => s.pending_corrections ?? []));
</script>
{#each unknown as source}
  <p class="unknown">Source coverage is unknown{source.reason ? `: ${source.reason}` : '.'}</p>
{/each}
{#if pending.length}
  <section class="pending" aria-label="Pending corrections">
    <strong>Pending corrections</strong>
    {#each pending as correction}
      <p>Awaiting receipt by {actorName(data, correction.session)} · message <code>{correction.comment}</code> · version {correction.version}</p>
    {/each}
  </section>
{/if}
<style>.unknown, .pending { color: var(--fg-muted); font-size: var(--fs-ui); overflow-wrap: anywhere; }.pending { border-left: 2px solid var(--line-strong); padding: 4px 8px; margin: 6px 0; }.pending p { margin: 4px 0; }code { overflow-wrap: anywhere; }</style>
