<script lang="ts">
  import type { Snippet } from 'svelte';
  import MessageImage from './MessageImage.svelte';
  import { actorName, type Comment, type Workspace } from './workspace.ts';
  // Where the surrounding view draws message pictures, load draws this record's too.
  let { data, record, load, controls, editing = false }: { data: Workspace; record: Comment; controls?: Snippet<[Comment]>; editing?: boolean; load?: (id: string) => Promise<string> } = $props();
  const at = $derived(new Date(record.recorded_at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }));
</script>
<details class="landing-record" data-comment={record.id}>
  <summary><span>Landing review record · {actorName(data, record.actor)}{record.main_at_write ? ' · written as main' : ''} · <time datetime={record.recorded_at}>{at}</time>{record.amended ? ' · Edited' : ''}</span></summary>
  <p class="note">A record for the landing check. It is not install approval, the current merge state or a Wiki review.</p>
  <!-- The record is shown exactly as written; its conclusion is judged by the landing rules, not here. -->
  {@render controls?.(record)}
  {#if !editing}<pre>{record.body}</pre>{/if}
  {#if load}{#each record.images ?? [] as image}<MessageImage {image} {load} />{/each}{/if}
  {#if record.amended}<p class="note">Original</p><pre>{record.amended.original}</pre>{/if}
</details>
<style>
  .landing-record { border-top: 1px solid var(--line); padding-top: var(--g2); margin: var(--g2) 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  summary::before { color: var(--fg); }
  summary { cursor: pointer; line-height: 1.5; overflow-wrap: anywhere; }
  .note { margin: var(--g1) 0; }
  pre { margin: var(--g1) 0; font-size: var(--fs-ui); white-space: pre-wrap; overflow-wrap: anywhere; color: var(--fg); }
  @media (max-width: 650px), (pointer: coarse) { summary { min-height: var(--tap); display: flex; align-items: center; gap: var(--g1); } }
</style>
