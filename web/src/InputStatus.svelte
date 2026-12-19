<script lang="ts">
  import { inputStatus } from './input-status.ts';
  import type { SavedSubmission, Thread, Workspace } from './workspace.ts';
  import Notice from './Notice.svelte';
  let { data, thread, connected, pending, busy, compact = false }: { data: Workspace; thread: Thread; connected: boolean; pending: SavedSubmission | null; busy: boolean; compact?: boolean } = $props();
  const local = $derived(pending?.actor === data.actor && pending.input.command.operation === 'comment' && pending.input.command.thread === thread.id);
  const status = $derived(inputStatus(data, thread, local ? pending?.previousComment ?? null : undefined));
</script>
{#if !compact || local || status}
  <Notice id="input-status" tag="div" class={`input-status${compact ? ' compact' : ''}`} aria-label="Latest input delivery">
    <p class:empty={!local}>{#if local}{pending?.committed ? 'Message saved; waiting for workspace update' : busy ? 'Sending saved message' : 'Message receipt unknown'}.{/if}</p>
    {#if compact}<p class:empty={!status}>{#if status}{local ? 'Last saved message: ' : 'Latest message: '}{status.label}{connected ? '' : ' · last observation'}{/if}</p>{/if}
  </Notice>
{/if}
<style>
  :global(.input-status) { flex-shrink: 0; color: var(--fg-muted); font-size: var(--fs-ui); line-height: 1.4; overflow-wrap: anywhere; }
  p { margin: var(--g0) 0; min-height: 1.4em; } :global(.input-status.compact) { min-height: 2.8em; } :global(.input-status.compact) p:first-child { height: 1.4em; min-height: 1.4em; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; } .empty { visibility: hidden; }
</style>
