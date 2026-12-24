<script lang="ts">
  import type { Snippet } from 'svelte';
  import Notice from './Notice.svelte';
  let { title, said = '', saving = false, failed = '', children }: { title: string; said?: string; saving?: boolean; failed?: string; children?: Snippet } = $props();
</script>

<div class="row">
  <div class="about"><span>{title}</span>{#if failed}<Notice id="setting-not-saved" tag="small" class="failed">{failed}</Notice>{:else if said || saving}<small>{#if saving}<span>Saving…</span>{/if}<span class:kept={saving}>{said}</span></small>{/if}</div>
  {#if children}<div class="control">{@render children()}</div>{/if}
</div>

<style>
  .row { display: flex; align-items: center; justify-content: space-between; gap: var(--g5); min-height: var(--tap); padding: var(--g1) 0; }
  .about { flex: 1; min-width: 0; display: grid; gap: var(--g0); font-size: var(--fs-body); overflow-wrap: anywhere; }
  small { display: grid; font-size: var(--fs-ui); line-height: 1.4; color: var(--dim); }
  small span { grid-area: 1 / 1; }
  .kept { visibility: hidden; }
  .about :global(.failed) { font-size: var(--fs-ui); line-height: 1.4; color: var(--err); }
  .control { flex: none; display: flex; align-items: center; gap: var(--g1); font-size: var(--fs-body); }
  .control :global(output) { min-width: var(--width-percent); text-align: center; font-variant-numeric: tabular-nums; }
  .control :global([role='switch']) { min-width: var(--width-thumb); color: var(--dim); box-shadow: inset 0 0 0 1px var(--line-strong); background: none; }
  .control :global([aria-checked='true']) { color: var(--fg); background: var(--on); font-weight: 700; }
</style>
