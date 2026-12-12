<script lang="ts">
  import { actorName, type Workspace } from './workspace.ts';
  let { data, open }: { data: Workspace; open: (thread: string) => void } = $props();
  const outstanding = $derived((data.promises ?? []).filter(p => p.status === 'open').sort ( (a, b) => a.deadline.localeCompare(b.deadline)));
  const closed = $derived((data.promises ?? []).filter(p => p.status !== 'open').toReversed());
</script>
{#if outstanding.length || closed.length}<section class="promises board-card" aria-label="Promises">
  {#if outstanding.length}
  <h2>Open promises · {outstanding.length}</h2>
    <ul>{#each outstanding as promise (promise.id)}<li><button onclick={() => open(promise.thread)}><strong>{actorName(data, promise.actor)}</strong> · {promise.checkable ? (promise.overdue ? 'Overdue' : 'Due') : '확인 불가'} <time datetime={promise.deadline}>{new Date(promise.deadline).toLocaleString()}</time><br />{promise.body}{#if promise.outcome_reference}<br />→ {promise.outcome_kind} {promise.outcome_reference}{promise.outcome_phase ? ` (${promise.outcome_phase})` : ''}{promise.outcome_holds ? ' · 조건 충족' : ''}{/if}</button></li>{/each}</ul>
  {/if}
  {#if closed.length}
  <h2>Closed promises · {closed.length}</h2>
    <ul>{#each closed as promise (promise.id)}<li><button onclick={() => open(promise.thread)}><strong>{actorName(data, promise.actor)}</strong> · {promise.status === 'fulfilled' ? 'Fulfilled' : 'Withdrawn'} <time datetime={promise.deadline}>{new Date(promise.deadline).toLocaleString()}</time><br />{promise.body}{#if promise.evidence}<br />Evidence: {promise.evidence}{/if}{#if promise.reason}<br />Reason: {promise.reason}{/if}</button></li>{/each}</ul>
  {/if}
</section>{/if}
<style>
  .promises { margin: var(--g5) 0; }
  h2 { font-size: var(--fs-read); margin: 0 0 var(--g2); } ul { list-style: none; margin: 0; padding: 0; } li + li { border-top: 1px solid var(--line); } button { text-align: left; background: none; color: inherit; padding: var(--g2) 0; width: 100%; overflow-wrap: anywhere; font-size: var(--fs-ui); } @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { button:hover { text-decoration: underline; } }
</style>
