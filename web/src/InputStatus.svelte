<script lang="ts">
  import { inputStatus } from './input-status.ts';
  import type { SavedSubmission, Thread, Workspace } from './workspace.ts';
  let { data, thread, connected, pending, busy, evidence }: { data: Workspace; thread: Thread; connected: boolean; pending: SavedSubmission | null; busy: boolean; evidence?: () => void } = $props();
  const local = $derived(pending?.actor === data.actor && pending.input.command.operation === 'comment' && pending.input.command.thread === thread.id);
  const status = $derived(inputStatus(data, thread, local ? pending?.previousComment ?? null : undefined));
</script>
{#if status || local}
  <div class="input-status" aria-label="Latest input delivery">
    {#if local}<p>{pending?.committed ? 'Message saved; waiting for workspace update' : busy ? 'Sending saved message' : 'Message receipt unknown'}.</p>{/if}
    {#if status}<p>{local ? 'Last saved message: ' : 'Latest message: '}{status.label}{connected ? '' : ' · last observation'}</p>
      {#if status.blocker}<p>Waiting behind {status.blocker.phase === 'retryable' && status.blocker.native_id ? 'an earlier recovery conflict' : status.blocker.phase === 'submitted' ? 'an earlier accepted notification' : 'an earlier uncertain delivery'}.</p>{/if}
      {#if status.conflict && status.conflict.id !== status.blocker?.id && !status.label.startsWith('Delivery recovery conflict')}<p>Delivery recovery conflict; inspect evidence.</p>{/if}
      {#if status.noConnector}<p>No available connector was observed.</p>{/if}
      {#if evidence && (status.blocker || status.conflict || status.label.startsWith('Delivery uncertain'))}<button onclick={evidence}>View delivery evidence</button>{/if}
    {/if}
  </div>
{/if}
<style>
  .input-status { flex-shrink: 0; color: #555; font-size: 12px; line-height: 1.4; overflow-wrap: anywhere; }
  p { margin: 2px 0; } button { font-size: 12px; padding: 2px 4px; }
</style>
