<script lang="ts">
  import type { Thread, Workspace } from './workspace.ts';
  let { data, thread }: { data: Workspace; thread: Thread } = $props();
  const unknown = $derived((data.work_sources ?? []).filter(s => s.thread === thread.id && s.state === 'unknown'));
</script>
{#each unknown as source}
  <p class="unknown">Source coverage is unknown{source.reason ? `: ${source.reason}` : '.'}</p>
{/each}
<style>.unknown { color: var(--fg-muted); font-size: var(--fs-ui); overflow-wrap: anywhere; }</style>
