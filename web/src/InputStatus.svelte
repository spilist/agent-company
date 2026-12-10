<script lang="ts">
  import { inputStatus } from './input-status.ts';
  import type { SavedSubmission, Thread, Workspace } from './workspace.ts';
  let { data, thread, connected, pending, busy, compact = false }: { data: Workspace; thread: Thread; connected: boolean; pending: SavedSubmission | null; busy: boolean; compact?: boolean } = $props();
  const local = $derived(pending?.actor === data.actor && pending.input.command.operation === 'comment' && pending.input.command.thread === thread.id);
  const status = $derived(inputStatus(data, thread, local ? pending?.previousComment ?? null : undefined));
</script>
  <div class="input-status" class:compact aria-label="Latest input delivery">
    <p class:empty={!local}>{#if local}{pending?.committed ? 'Message saved; waiting for workspace update' : busy ? 'Sending saved message' : 'Message receipt unknown'}.{/if}</p>
    {#if status}<p>{local ? 'Last saved message: ' : 'Latest message: '}{status.label}{connected ? '' : ' · last observation'}</p>
    {/if}
  </div>
<style>
  .input-status { flex-shrink: 0; min-height: 2.8em; color: var(--fg-muted); font-size: var(--fs-ui); line-height: 1.4; overflow-wrap: anywhere; }
  p { margin: 2px 0; min-height: 1.4em; } p:last-child { min-height: 2.8em; }.compact p:last-child { min-height: 1.4em; }.empty { visibility: hidden; }
</style>
