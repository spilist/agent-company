<script lang="ts">
  import { actorName, type Workspace } from './workspace.ts';
  let { data, open }: { data: Workspace; open: (thread: string) => void } = $props();
  const outstanding = $derived((data.promises ?? []).filter(p => p.status === 'open').sort ( (a, b) => a.deadline.localeCompare(b.deadline)));
</script>
{#if outstanding.length}<section class="promises" aria-label="Open promises">
  <h2>Open promises · {outstanding.length}</h2>
  {#if outstanding.length}
    <ul>{#each outstanding as promise (promise.id)}<li><button onclick={() => open(promise.thread)}><strong>{actorName(data, promise.actor)}</strong> · {promise.checkable ? (promise.overdue ? 'Overdue' : 'Due') : '확인 불가'} <time datetime={promise.deadline}>{new Date(promise.deadline).toLocaleString()}</time><br />{promise.body}{#if promise.outcome_reference}<br />→ {promise.outcome_kind} {promise.outcome_reference}{promise.outcome_phase ? ` (${promise.outcome_phase})` : ''}{promise.outcome_holds ? ' · 조건 충족' : ''}{/if}</button></li>{/each}</ul>
  {:else}<p>No open promises.</p>{/if}
</section>{/if}
<style>
  .promises { border: 1px solid var(--line-strong); border-radius: var(--r-l); padding: 8px 10px; margin: 12px 0; }
  h2 { font-size: var(--fs-read); margin: 0 0 6px; } p { color: var(--dim); margin: 0; font-size: var(--fs-ui); } ul { list-style: none; margin: 0; padding: 0; } li + li { border-top: 1px solid var(--line); } button { text-align: left; background: none; color: inherit; padding: 6px 0; width: 100%; overflow-wrap: anywhere; font-size: var(--fs-ui); } button:hover { text-decoration: underline; }
</style>
