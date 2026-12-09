<script lang="ts">
  import type { Workspace, Condition } from './workspace.ts';
  let { data }: { data: Workspace } = $props();
  const all = $derived(data.conditions ?? []);
  const count = (level: Condition['level']) => all.filter(c => c.level === level).length;
  const names = (level: Condition['level']) => all.filter(c => c.level === level).map(c => c.subject).join(', ');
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
  <details class="conditions" aria-label="Standing conditions" role="region">
    <summary><strong>Conditions</strong><span class="line">{#if count('attention')}<span class="attention" data-count="attention">▲ {count('attention')} {count('attention') === 1 ? 'needs' : 'need'} attention: {names('attention')}</span>{/if}{#if count('unknown')}<span data-count="unknown">? {count('unknown')} unknown: {names('unknown')}</span>{/if}<span class="muted" data-count="ok">{count('ok')} fine{count('attention') + count('unknown') ? '' : ' · nothing needs attention'}</span></span></summary>
    {#each all as c (`${c.session}/${c.subject}`)}
      <p class="row" class:attention={c.level === 'attention'} data-level={c.level}><span class="mark" aria-hidden="true">{mark[c.level]}</span><span class="state">{state[c.level]}</span><b>{c.subject}</b><span class="note">{note(c)}</span>{#if c.occurrence}<span class="duty" data-duty={c.occurrence.placement}>{c.occurrence.state} · since <time datetime={c.occurrence.began_at}>{when(c.occurrence.began_at)}</time></span>{/if}<span class="muted">{#if !c.stale}since <time datetime={c.since}>{when(c.since)}</time>{' · '}{/if}{label(c)}</span></p>
    {/each}
  </details>
{/if}

<style>
  .conditions { padding: 6px 0; border-bottom: 1px solid var(--line); font-size: var(--fs-body); }
  summary { display: flex; gap: var(--g5); align-items: baseline; cursor: pointer; min-width: 0; }
  summary strong { font-size: var(--fs-read); letter-spacing: .03em; flex: none; }
  summary::after { content: '▸'; color: var(--dim); flex: none; order: 3; }
  .conditions[open] summary::after { content: '▾'; }
  .line { display: flex; gap: 14px; min-width: 0; white-space: nowrap; overflow: hidden; }
  .line span { overflow: hidden; text-overflow: ellipsis; }
  .line .muted { flex: none; }
  .line .attention, .row.attention .mark, .row.attention .state { color: var(--err); }
  .row { display: flex; flex-wrap: wrap; gap: 2px 8px; margin: 0; padding: 2px 0 2px 4px; overflow-wrap: anywhere; }
  .row:first-of-type { margin-top: 4px; }
  .state { font-weight: 600; }
  .duty { color: var(--need); }
  .muted { color: var(--dim); }
</style>
