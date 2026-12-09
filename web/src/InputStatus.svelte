<script lang="ts">
  import { inputStatus } from './input-status.ts';
  import type { SavedSubmission, Thread, Workspace } from './workspace.ts';
  let { data, thread, connected, pending, busy }: { data: Workspace; thread: Thread; connected: boolean; pending: SavedSubmission | null; busy: boolean } = $props();
  const local = $derived(pending?.actor === data.actor && pending.input.command.operation === 'comment' && pending.input.command.thread === thread.id);
  const status = $derived(inputStatus(data, thread, local ? pending?.previousComment ?? null : undefined));
</script>
{#if status || local}
  <div class="input-status" aria-label="Latest input delivery">
    {#if local}<p>{pending?.committed ? 'Message saved; waiting for workspace update' : busy ? 'Sending saved message' : 'Message receipt unknown'}.</p>{/if}
    {#if status}<p>{local ? 'Last saved message: ' : 'Latest message: '}{status.label}{connected ? '' : ' · last observation'}</p>
    {/if}
  </div>
{/if}
<style>
  .input-status { flex-shrink: 0; color: var(--fg-muted); font-size: var(--fs-ui); line-height: 1.4; overflow-wrap: anywhere; }
  p { margin: 2px 0; }
</style>
