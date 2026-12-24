<script lang="ts">
  import { actorName, addressOf, inside, placeOf, stamp, type HomePromise, type Listing, type PromiseRecord, type Workspace } from './workspace.ts';
  let { data, root, open }: { data: Listing & Partial<Pick<Workspace, 'promises' | 'retro'>>; root: string; open: (thread: string) => void } = $props();
  type Promised = HomePromise & Partial<PromiseRecord>;
  const every = $derived<Promised[]>(data.promises ?? data.home?.promises ?? []);
  const outstanding = $derived(every.filter(p => !p.status || p.status === 'open').toSorted((a, b) => a.deadline.localeCompare(b.deadline)));
  const closed = $derived(every.filter(p => p.status && p.status !== 'open').toReversed());
  const late = $derived(outstanding.filter(p => p.overdue).length);
  const retro = $derived(data.retro?.latest);
  const at = (id: string) => { const thread = data.threads.find(t => t.id === id); return thread ? addressOf(data, root, placeOf(data, thread), id) : `${root}other/${encodeURIComponent(id)}`; };
  const state = (p: Promised) => p.status === 'fulfilled' ? 'Kept' : p.status === 'withdrawn' ? 'Withdrawn' : p.checkable === false ? 'Cannot be checked, due' : p.overdue ? 'Overdue since' : 'Due';
</script>

{#snippet promise(p: Promised)}
  <p data-promise={p.id} data-overdue={p.overdue}><a href={at(p.thread)} onclick={e => inside(e, () => open(p.thread))}>{p.body}</a><br />{state(p)} <time datetime={p.deadline}>{stamp(p.deadline)}</time> · {actorName(data, p.actor)}{p.outcome_reference ? ` · ${p.outcome_kind} ${p.outcome_reference}${p.outcome_phase ? `, ${p.outcome_phase}` : ''}` : ''}{p.outcome_holds ? ' · condition met' : ''}{p.evidence ? ` · evidence ${p.evidence}` : ''}{p.reason ? ` · ${p.reason}` : ''}</p>
{/snippet}

{#if every.length}
  <details class="board-row" aria-label="Promises"><summary><b>Promises</b><span>{outstanding.length} open{late ? `, ${late} overdue since ${stamp(outstanding.find(p => p.overdue)!.deadline)}` : ''}{closed.length ? ` · ${closed.length} closed` : ''}</span></summary>
    {#each [...outstanding, ...closed] as p (p.id)}{@render promise(p)}{/each}
  </details>
{/if}
{#if data.retro}<p class="board-row" aria-label="Daily retro"><b>Daily retro</b>{#if retro}<a href={at(retro.thread)} onclick={e => inside(e, () => open(retro.thread))}>{stamp(retro.window_end)}</a>{:else}<span>No retro yet</span>{/if}</p>{/if}
