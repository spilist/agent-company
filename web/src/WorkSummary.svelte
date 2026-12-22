<script lang="ts">
  import { onMount } from 'svelte';
  import { causes, pickup, type Cause } from './blocked.ts';
  import { actorName, addressOf, elapsed, placeOf, threadTitle, type HomeBlock, type Listing, type Thread } from './workspace.ts';
  let { data, root, open, zoom }: { data: Listing; root: string; open: (thread: string) => void; zoom: (key: string) => void } = $props();
  const FEW = 3;
  let whole = $state(false), clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const home = $derived(data.home);
  const found = $derived(causes(home?.blocked ?? []));
  const shown = $derived(whole ? found : found.slice(0, FEW));
  const ready = $derived((home?.goals ?? []).reduce((sum, goal) => sum + goal.ready, 0));
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const threadOf = (id: string | null) => id ? data.threads.find(t => t.id === id) : undefined;
  const threadLink = (thread: Thread) => ({ href: addressOf(data, root, placeOf(data, thread), thread.id), run: () => open(thread.id) });
  const linkOf = (row: HomeBlock) => { const thread = threadOf(row.thread); return thread ? threadLink(thread) : { href: addressOf(data, root, `mission:${row.mission}`), run: () => zoom(`mission:${row.mission}`) }; };
  const sessionName = (session: string) => { const label = actorName(data, session); if (label !== session) return label; const engine = (data.sessions.find(s => s.id === session) as { engine?: string; } | undefined)?.engine; return engine ? `${engine[0].toUpperCase()}${engine.slice(1)} worker` : session; };
  const who = (row: HomeBlock) => !row.who ? '' : row.main ? 'main' : row.former ? `${sessionName(row.who)} (former main)` : sessionName(row.who);
  const facts = (cause: Cause, row: HomeBlock) => [cause.rows.length > 1 ? '' : cause.reason, who(row), row.since ? elapsed(row.since, clock) : ''].filter(Boolean).join(' · ');
</script>

{#snippet task(cause: Cause, row: HomeBlock, label: string)}
  {@const link = linkOf(row)}
  <p class="blocked-row" class:line={!whole} data-blocked={row.task} data-state={row.state}>{#if label}<b>{label}</b>{' '}{/if}<a href={link.href} onclick={e => inside(e, link.run)}>{row.title} ↗</a>{' '}<span class="why">{facts(cause, row)}</span></p>
{/snippet}

{#if home && (found.length || home.machines?.length || home.requests?.length || data.seat?.failing)}
  <div class="work-summary board-section" data-work-summary>
    {#if found.length}
      <section aria-label="Blocked and waiting">
        <p class="head section-title"><strong>Blocked and waiting</strong><span class="count">{home.blocked.length}</span><button class="all" aria-expanded={whole} onclick={() => whole = !whole}>{whole ? 'Show less' : found.length > FEW ? `Show all ${home.blocked.length}` : 'Show in full'}</button></p>
        {#each shown as cause (cause.key)}
          {#if cause.rows.length === 1}{@render task(cause, cause.rows[0]!, cause.label)}
          {:else}
            <p class="blocked-row" class:line={!whole} data-cause={cause.rows.length}><b>{cause.label}</b>{' '}<span class="many">{cause.rows.length} tasks</span>{' '}<span class="why">{cause.reason}</span></p>
            {#if whole}{#each cause.rows as row (row.task)}{@render task(cause, row, '')}{/each}{/if}
          {/if}
        {/each}
      </section>
    {/if}
    <div>
      {#if home.machines?.length || data.seat?.failing}
        <details class="more-work" data-workers>
          <summary class:failing={data.seat?.failing}>{pickup(data.seat, ready)}</summary>
          <p class="blocked-row">Last check {data.seat?.reason ?? 'not recorded'}</p>
          {#each home.machines ?? [] as machine}<p class="blocked-row">{machine}</p>{/each}
        </details>
      {/if}
      {#if home.requests?.length}
        <details class="more-work" data-requests>
          <summary>Requests without a task ({home.requests.length + (home.requests_more ?? 0)})</summary>
          {#each home.requests as id (id)}
            {@const thread = threadOf(id)}
            {#if thread}{@const link = threadLink(thread)}<p class="blocked-row"><a href={link.href} onclick={e => inside(e, link.run)}>{threadTitle(data, thread)} ↗</a></p>{/if}
          {/each}
          {#if home.requests_more}<p class="blocked-row">{home.requests_more} more under Open goals and conversations</p>{/if}
        </details>
      {/if}
    </div>
  </div>
{/if}

<style>
  .work-summary { display: grid; gap: 0 var(--g5); }
  .work-summary > * { min-width: 0; }
  .count { color: var(--dim); }
  .all { margin-left: auto; padding: 0; background: none; text-decoration: underline; font-size: var(--fs-ui); min-height: var(--tap); }
  .blocked-row { margin: var(--g1) 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .blocked-row b { color: var(--dim); font-weight: 600; }
  .why { color: var(--dim); }
  .line { display: flex; gap: var(--g2); white-space: nowrap; }
  .line b, .line .many { flex: none; }
  .line a, .line .why { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .more-work { color: var(--dim); font-size: var(--fs-ui); }
  .more-work summary { cursor: pointer; min-height: var(--tap); display: flex; align-items: center; overflow-wrap: anywhere; }
  .more-work summary.failing { color: var(--need); }
  @media (min-width: 900px) { .work-summary:has(section) { grid-template-columns: minmax(0, 2fr) minmax(0, 1fr); } }
</style>
