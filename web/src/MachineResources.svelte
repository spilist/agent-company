<script lang="ts">
  import Notice from './Notice.svelte';
  import { diskLabel } from '../../vendor/overlord/web/src/metrics';
  import type { Listing } from './workspace.ts';
  import { resources, series, type Roster } from './machine-resources.ts';
  import { poll } from './rail-poll.ts';

  let { root, token, seat, roster }: { roster: (hosts: Roster) => void; root: string; token: string; seat: Listing['seat'] } = $props();
  const kinds = [['cpu', 'CPU'], ['mem', 'Memory'], ['gpu', 'GPU']] as const;
  let reading = $state.raw<ReturnType<typeof resources>>();
  let failure = $state('');
  const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour12: false, hour: '2-digit', minute: '2-digit', second: '2-digit' });
  $effect(() => {
    reading = undefined;
    failure = '';
    let last = 0;
    return poll(root, token, 'machine-resources', resources, next => {
      if (next.end < last) {
        reading = undefined;
        failure = 'Clock changed · waiting for a current reading';
        return;
      }
      last = next.end;
      roster(next.hosts.map(({ host, local }) => ({ host, local })));
      reading = next;
      failure = '';
    }, denied => {
      reading = undefined;
      failure = denied ? 'Commander access required' : 'Resources unavailable · retrying';
    }, () => { if (document.hidden) reading = undefined; });
  });
</script>

<div class="range">
  <h2>Resources</h2>
  <span>15 min · 0–100%{#if reading} · {clock(reading.end)}{/if}</span>
</div>
{#if reading}
  {@const end = reading.end}
  <div class="overview">
    {#each reading.hosts as h (h.host)}
      {@const survey = seat?.machines?.find(m => m.host === h.host && m.local === h.local)}
      {@const ready = survey?.agents.filter(a => a.availability === 'Fit').length}
      {@const metrics = h.metrics}
      {@const disk = metrics?.disk}
      {@const samples = metrics?.samples ?? []}
      {@const latest = samples.at(-1)}
      {@const plots = kinds.map(([key, label]) => ({ key, label, ...series(samples, key, end) }))}
      {@const stale = plots[0]?.stale}
      <article class="host" data-resource={h.host} aria-label={h.host}>
        <div class="identity">
          <div class="name">
            <h3>{h.host}</h3>
            {#if !latest || stale}
              <Notice id="machine-resource-failure" class="problem" tag="span">
                {#if !metrics}{h.activity ? 'Metrics unavailable' : 'No response'}{:else if !latest}No samples{:else if latest.at > end}Clock ahead{:else}Stale · {clock(latest.at)}{/if}
              </Notice>
            {:else}
              <span>{clock(latest.at)}</span>
            {/if}
          </div>
          <div class="activity">
            {#if h.activity}
              {@const a = h.activity}
              {#if a.working + a.idle + a.waiting + a.unknown + a.other === 0}
                <span>No agent windows</span>
              {:else}
                {#if a.working}<strong>{a.working} working</strong>{/if}
                {#if a.waiting}<strong class="waiting">{a.waiting} waiting</strong>{/if}
                {#if a.idle}<span>{a.idle} idle</span>{/if}
                {#if a.unknown}<span>{a.unknown} unknown</span>{/if}
                {#if a.other}<span>{a.other} unregistered</span>{/if}
              {/if}
            {:else}<span>Activity unknown</span>{/if}
          </div>
          <div class="assignment">
            {#if h.slots}
              <strong>{h.slots.held}/{h.slots.total} slots held</strong>
            {:else if h.starts}
              <strong>{h.starts.registered} registered · {h.starts.reserved} reserved</strong>
            {:else}
              <strong>{h.local ? 'Slots unknown' : 'Starts unknown'}</strong>
            {/if}
            <span>{survey?.checked_at == null ? 'No survey' : !survey.fresh ? 'Survey stale' : ready ? ready + ' ready' : survey.agents.some(a => a.availability !== 'No reading') ? 'None ready' : 'No CLI readings'}{#if seat && !seat.enabled} · Auto off{/if}</span>
          </div>
        </div>
        {#each plots as plot (plot.key)}
          <div class="value" data-metric={plot.key}>
            <div class="metric"><span>{plot.label}</span>
              <strong>{plot.value === null ? '—' : Math.round(plot.value) + '%'}</strong>
            </div>
            {#if plot.line}
              <svg class:old={stale} viewBox="0 0 300 100" preserveAspectRatio="none" aria-hidden="true">
                <path d="M0 50H300" stroke="var(--line-strong)" stroke-dasharray="2 3" vector-effect="non-scaling-stroke" />
                <path d={plot.area} fill="currentColor" opacity=".13" />
                <path d={plot.line} fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" />
              </svg>
            {:else}
              <span class="empty">No data</span>
            {/if}
            {#if plot.key === 'mem' && metrics?.memTotal}<span class="total">{diskLabel(metrics.memTotal)} total</span>{/if}
          </div>
        {/each}
        <div class="space">
          <span>Home free</span>
          <strong>{disk ? diskLabel(disk.available) : '—'}</strong>
          {#if disk}
            <svg class="track" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true">
              <rect width="100" height="4" fill="var(--surface-press)" />
              <rect width={100 * disk.available / disk.total} height="4" fill="var(--fg-muted)" />
            </svg>
            <span>{diskLabel(disk.total)} total</span>
          {:else}<span>No data</span>{/if}
        </div>
      </article>
    {:else}
      <p>No machines configured.</p>
    {/each}
  </div>
  {#if reading.hosts.length}
    <p class="key">Activity counts observed agent windows. Ready counts eligible CLIs. Slots and peer starts are tracked separately.</p>
  {/if}
{:else if failure}
  <Notice id="machine-resource-failure" class="problem">{failure}</Notice>
{:else}
  <p>Reading machine resources…</p>
{/if}

<style>
  h2, h3, p { margin: 0; }
  h2 { font: 650 var(--fs-title)/1.4 var(--sans); }
  h3 { font: 650 var(--fs-input)/1.4 var(--sans); }
  .range, .metric, .name, .assignment { display: flex; align-items: baseline; flex-wrap: wrap; gap: 0 var(--g3); }
  .range { justify-content: space-between; margin-bottom: var(--g5); }
  .range span, .key, .empty, .name span, .total, .space span { font-size: var(--fs-ui); color: var(--fg-muted); }
  .overview { background: var(--row); border: 1px solid var(--line-strong); border-radius: var(--r-l); }
  .host { display: grid; grid-template-columns: 1.5fr repeat(3, minmax(0, 1fr)) .85fr; gap: var(--g8); padding: var(--g7) var(--g8); font-variant-numeric: tabular-nums; align-items: center; }
  .host > * { min-width: 0; overflow-wrap: anywhere; }
  .host + .host { border-top: 1px solid var(--line-strong); }
  .identity, .space { display: grid; gap: var(--g1); }
  .activity { display: flex; flex-wrap: wrap; gap: 0 var(--g4); color: var(--fg-muted); font-size: var(--fs-ui); }
  .activity strong { color: var(--fg); font-weight: 600; }
  .activity .waiting { color: var(--need); }
  .assignment { color: var(--fg-muted); font-size: var(--fs-ui); }
  .assignment span::before { content: "·"; margin-right: var(--g3); }
  .assignment strong { color: var(--fg); font-weight: 500; }
  .value { align-self: start; }
  .metric { justify-content: space-between; align-items: center; color: var(--fg-muted); }
  .metric strong, .space strong { font: 650 var(--fs-title)/1.25 var(--sans); font-variant-numeric: tabular-nums; color: var(--fg); }
  .empty, .value svg { display: block; height: var(--g11); margin-top: var(--g2); }
  .value svg { width: 100%; color: var(--work); overflow: visible; border-bottom: 1px solid var(--line-strong); }
  .old { color: var(--dim); }
  .empty { display: grid; place-content: center; background: var(--surface); border-radius: var(--r-s); }
  .total { display: block; margin-top: var(--g1); }
  .track { width: 100%; height: var(--g2); border-radius: var(--r-s); }
  .range ~ :global(.problem), .name :global(.problem) { color: var(--err); font-size: var(--fs-ui); }
  .key { margin-top: var(--g3); }
  @media (max-width: 920px) {
    .host { grid-template-columns: repeat(3, minmax(0, 1fr)) 1.05fr; gap: var(--g3) var(--g5); padding: var(--g5); }
    .identity { grid-column: 1 / -1; gap: var(--g0); }
    .name { justify-content: space-between; }
    .assignment { gap: 0 var(--g3); }
    .space { align-self: start; }
    .metric, .space { display: grid; gap: 0; font-size: var(--fs-ui); }
    .metric strong, .space strong { font-size: var(--fs-input); }
    .empty, .value svg { height: var(--g9); margin-top: var(--g1); }
    .track { margin-block: var(--g5) var(--g4); }
    .space span, .total { font-size: var(--fs-meta); }
  }
  @media (max-width: 490px) {
    .host { padding: var(--g4) var(--g5); gap: var(--g2) var(--g4); }
    .space span:last-child, .total { line-height: 1.2; margin-top: var(--g0); }
    .range { margin-bottom: var(--g3); }
    h3 { font-size: var(--fs-read); }
  }
</style>
