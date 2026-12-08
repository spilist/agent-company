<script lang="ts">
  import type { Workspace, Condition } from './workspace.ts';
  let { data }: { data: Workspace } = $props();
  const order = { attention: 0, unknown: 1, ok: 2 };
  const all = $derived((data.conditions ?? []).slice().sort((a, b) => order[a.level] - order[b.level] || a.subject.localeCompare(b.subject)));
  const open = $derived(all.filter(c => c.level !== 'ok'));
  const quiet = $derived(all.filter(c => c.level === 'ok'));
  const label = (c: Condition) => data.sessions.find(s => s.id === c.source)?.label ?? c.source;
  const when = (value: string) => new Date(value).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  function note(c: Condition): string {
    if (c.stale) return `No report since ${when(c.observed_at)}; last reported ${c.reported === 'ok' ? 'as fine' : c.reported === 'attention' ? 'as needing attention' : 'as unknown'}.`;
    return c.summary || (c.level === 'unknown' ? 'The check could not tell.' : '');
  }
</script>

{#if all.length}
  <section class="conditions" aria-label="Standing conditions">
    <strong>Conditions</strong>
    <div class="rows">
      {#each open as c (`${c.source}/${c.subject}`)}
        <p class="row" class:attention={c.level === 'attention'} data-level={c.level}><span class="mark" aria-hidden="true">{c.level === 'attention' ? '▲' : '?'}</span><span class="state">{c.level === 'attention' ? 'Needs attention' : 'Unknown'}</span><b>{c.subject}</b><span class="note">{note(c)}</span><span class="muted">{#if !c.stale}since <time datetime={c.since}>{when(c.since)}</time> · {/if}{label(c)}</span></p>
      {/each}
      {#if quiet.length}
        <details><summary>{quiet.length} fine{open.length ? '' : ' · nothing needs attention'}</summary>{#each quiet as c (`${c.source}/${c.subject}`)}<p class="row" data-level="ok"><span class="mark" aria-hidden="true">✓</span><b>{c.subject}</b><span class="note">{c.summary}</span><span class="muted">since <time datetime={c.since}>{when(c.since)}</time> · {label(c)}</span></p>{/each}</details>
      {/if}
    </div>
  </section>
{/if}

<style>
  .conditions { display: flex; gap: 12px; align-items: baseline; padding: 8px 0; border-bottom: 1px solid #eee; font-size: 13px; }
  .conditions strong { font-size: 16px; }
  .rows { min-width: 0; flex: 1; }
  .row { display: flex; flex-wrap: wrap; gap: 2px 8px; margin: 0; padding: 2px 0; overflow-wrap: anywhere; }
  .row.attention .mark, .row.attention .state { color: #b42318; }
  .state { font-weight: 600; }
  .muted, summary { color: #666; }
  details .row { padding-left: 4px; }
  summary { cursor: pointer; padding: 2px 0; }
  @media (max-width: 650px) { .conditions { display: block; } }
</style>
