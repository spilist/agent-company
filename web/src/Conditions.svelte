<script lang="ts">
  import type { Workspace, Condition } from './workspace.ts';
  let { data, subjects }: { data: Workspace; subjects?: string[] } = $props();
  const all = $derived((data.conditions ?? []).filter(c => !subjects || subjects.includes(c.subject)).sort((a, b) => {
    const order: Record<string, number> = { attention: 0, unknown: 1, ok: 2 };
    const d = (order[a.level] ?? 3) - (order[b.level] ?? 3);
    return d !== 0 ? d : a.subject.localeCompare(b.subject);
  }));
  const label = (c: Condition) => data.sessions.find(s => s.id === c.session)?.label ?? c.session;
  const when = (value: string) => new Date(value).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const state = { attention: 'Needs attention', unknown: 'Unknown', ok: 'Fine' };
  function note(c: Condition): string {
    if (c.stale && c.observed_at) return `No report since ${when(c.observed_at)}; last reported ${c.reported === 'ok' ? 'as fine' : c.reported === 'attention' ? 'as needing attention' : 'as unknown'}.`;
    return c.summary || (c.level === 'unknown' ? 'The check could not tell.' : '');
  }
</script>

{#if all.length}
  <section class="conditions" aria-label="Standing conditions">
    {#each all as c (`${c.session}/${c.subject}`)}
      <p class="row" class:attention={c.level === 'attention'} data-level={c.level}><b>{c.subject}</b><span class="state">{state[c.level]}</span><span class="note">{note(c)}</span>{#if c.occurrence}<span class="duty" data-duty={c.occurrence.placement}>{c.occurrence.state} · since <time datetime={c.occurrence.began_at}>{when(c.occurrence.began_at)}</time></span>{/if}<span class="muted">{#if !c.stale}since <time datetime={c.since}>{when(c.since)}</time>{' · '}{/if}{label(c)}</span></p>
    {/each}
  </section>
{/if}

<style>
  .conditions { font-size: var(--fs-body); }
  .row[data-level='attention'] .state { color: var(--err); }
  .row[data-level='attention'] .state, .row[data-level='attention'] b { font-weight: 700; }
  .row { display: flex; flex-wrap: wrap; gap: var(--g0) var(--g3); margin: 0; padding: var(--g0) 0 var(--g0) var(--g1); overflow-wrap: anywhere; }
  .state { font: 600 var(--fs-tag)/1.4 var(--sans); letter-spacing: .05em; text-transform: uppercase; color: var(--dim); }
  .muted { color: var(--dim); }
</style>
