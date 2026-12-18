<script lang="ts">
  import Spark from './Spark.svelte';
  import { diskGauge, diskLabel, type Metrics } from './metrics';

  let { metrics, now, stale }: { metrics: Metrics | null; now: number; stale: boolean } = $props();
  const disk = $derived(stale ? null : metrics?.disk ?? null);
  const free = $derived(disk ? diskLabel(disk.available) : '—');
  const gauge = $derived(diskGauge(disk));
  const title = $derived(disk
    ? `Home free · ${free} of ${diskLabel(disk.total)}`
    : 'Home free · unavailable' + (stale ? ' · offline' : ''));
</script>

{#each [['CPU', 'cpu'], ['GPU', 'gpu'], ['MEM', 'mem']] as const as [label, key] (key)}
  <Spark {label} {key} {now} showLabel={true} {metrics} {stale} />
{/each}
<span class="disk" role="img" aria-label={title} {title}>
  <span class="label" data-short={disk ? 'H' : '—'}>Home free</span>
  <span class="value">{free}</span>
  <span class="level" style:width={gauge.fill + '%'} style:background={gauge.color}></span>
</span>

<style>
  .disk {
    container-type: inline-size;
    flex: 0 1 calc(58px * var(--ui-scale, 1));
    position: relative;
    display: grid;
    place-items: center;
    min-width: 0;
    height: calc(22px * var(--ui-scale, 1));
    padding-bottom: calc(2px * var(--ui-scale, 1));
    box-sizing: border-box;
    background: var(--tone-15p5-8);
    color: var(--fg);
    font: 600 calc(10px * var(--ui-scale, 1))/1 var(--mono);
    letter-spacing: 0;
    white-space: nowrap;
    overflow: hidden;
  }
  .label { font-size: min(17cqi, .9em); }
  .value { font-size: min(26cqi, 1em); }
  .level { position: absolute; inset: auto auto 0 0; height: calc(2px * var(--ui-scale, 1)); }
  @container (width < 4.5em) {
    .label { font-size: 0; }
    .label::before { content: 'Free'; font-size: calc(9px * var(--ui-scale, 1)); }
  }
  @container (width < 3em) {
    .value { display: none; }
    .label::before { content: attr(data-short); }
  }
</style>
