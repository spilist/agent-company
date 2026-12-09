<script lang="ts">
  import type { Workspace, Condition } from './workspace.ts';
  let { data, subjects }: { data: Workspace; subjects?: string[] } = $props();
  const all = $derived((data.conditions ?? []).filter(c => !subjects || subjects.includes(c.subject)));
  const label = (c: Condition) => data.sessions.find(s => s.id === c.session)?.label ?? c.session;
  const when = (value: string) => new Date(value).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  const state = { attention: 'Needs attention', unknown: 'Unknown', ok: 'Fine' };
  const mark = { attention: '▲', unknown: '?', ok: '✓' };
  function note(c: Condition): string {
    if (c.stale) return `No report since ${when(c.observed_at)}; last reported ${c.reported === 'ok' ? 'as fine' : c.reported === 'attention' ? 'as needing attention' : 'as unknown'}.`;
    return c.summary || (c.level === 'unknown' ? 'The check could not tell.' : '');
  }
</script>

{#if all.length}
  <section class="conditions" aria-label="Standing conditions">
    {#each all as c (`${c.session}/${c.subject}`)}
      <p class="row" class:attention={c.level === 'attention'} data-level={c.level}><span class="mark" aria-hidden="true">{mark[c.level]}</span><span class="state">{state[c.level]}</span><b>{c.subject}</b><span class="note">{note(c)}</span>{#if c.occurrence}<span class="duty" data-duty={c.occurrence.placement}>{c.occurrence.state} · since <time datetime={c.occurrence.began_at}>{when(c.occurrence.began_at)}</time></span>{/if}<span class="muted">{#if !c.stale}since <time datetime={c.since}>{when(c.since)}</time>{' · '}{/if}{label(c)}</span></p>
    {/each}
  </section>
{/if}

<style>
  .conditions { font-size: var(--fs-body); }
  .attention, .row.attention .mark { color: var(--err); }
  .row { display: flex; flex-wrap: wrap; gap: 2px 8px; margin: 0; padding: 2px 0 2px 4px; overflow-wrap: anywhere; }
  .row.attention .state, .row.attention b { font-weight: 700; }
  .state { font-weight: 600; }
  .muted { color: var(--dim); }
</style>
