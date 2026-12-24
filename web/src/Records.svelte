<script lang="ts">
  import { actorName, stamp, type HomePromise, type Listing, type PromiseRecord, type Workspace } from './workspace.ts';
  let { data, open }: { data: Listing & Partial<Pick<Workspace, 'promises' | 'retro'>>; open: (thread: string) => void } = $props();
  type Promised = HomePromise & Partial<PromiseRecord>;
  const every = $derived<Promised[]>(data.promises ?? data.home?.promises ?? []);
  const outstanding = $derived(every.filter(p => !p.status || p.status === 'open').toSorted((a, b) => a.deadline.localeCompare(b.deadline)));
  const closed = $derived(every.filter(p => p.status && p.status !== 'open').toReversed());
  const late = $derived(outstanding.filter(p => p.overdue).length);
  const retro = $derived(data.retro?.latest);
  const state = (p: Promised) => p.status === 'fulfilled' ? 'Kept' : p.status === 'withdrawn' ? 'Withdrawn' : p.checkable === false ? 'Cannot be checked, due' : p.overdue ? 'Overdue since' : 'Due';
</script>

{#snippet promise(p: Promised)}
  <p data-promise={p.id} data-overdue={p.overdue}><button onclick={() => open(p.thread)}>{p.body}</button><br />{state(p)} <time datetime={p.deadline}>{stamp(p.deadline)}</time> · {actorName(data, p.actor)}{p.outcome_reference ? ` · ${p.outcome_kind} ${p.outcome_reference}${p.outcome_phase ? `, ${p.outcome_phase}` : ''}` : ''}{p.outcome_holds ? ' · condition met' : ''}{p.evidence ? ` · evidence ${p.evidence}` : ''}{p.reason ? ` · ${p.reason}` : ''}</p>
{/snippet}

{#if every.length}
  <details class="board-row" aria-label="Promises"><summary><b>Promises</b><span>{outstanding.length} open{late ? `, ${late} overdue since ${stamp(outstanding.find(p => p.overdue)!.deadline)}` : ''}{closed.length ? ` · ${closed.length} closed` : ''}</span></summary>
    {#each [...outstanding, ...closed] as p (p.id)}{@render promise(p)}{/each}
  </details>
{/if}
{#if data.retro}<p class="board-row" aria-label="Daily retro"><b>Daily retro</b>{#if retro}<button onclick={() => open(retro.thread)}>{stamp(retro.window_end)}</button>{:else}<span>No retro yet</span>{/if}</p>{/if}
