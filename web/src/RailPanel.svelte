<script lang="ts">
  import Machines from './Machines.svelte';
  import Notice from './Notice.svelte';
  import Limits from './Limits.svelte';
  import { elapsed, limits } from './limits.ts';
  import { isFirst, type First, type Machine, type Workspace } from './workspace.ts';
  export type RailPanelName = 'Tokens' | 'Machines';
  let { data, root, token, open, active, whole }: {
    data: First | Workspace; root: string; token: string;
    open: (thread: string) => void; active: RailPanelName | undefined; whole?: () => void;
  } = $props();
  const full = $derived(isFirst(data) ? undefined : data);
  let quotas = $state<ReturnType<typeof limits>>();
  let usage = $state(false);
  let quotaError = $state('');
  let now = $state(Date.now());
  let panel: HTMLDivElement;
  const source = $derived(data.actor === 'commander' && data.overlord);
  $effect(() => {
    quotas = undefined;
    quotaError = '';
    if (!active) return;
    panel.scrollTop = 0;
    if (!source) return;
    const url = root.replace(/\/$/, '') + '/api/quotas';
    const headers = { Authorization: 'Bearer ' + token };
    let timer: ReturnType<typeof setTimeout>;
    let request: AbortController | undefined;
    function stop() {
      clearTimeout(timer);
      request?.abort();
    }
    async function poll() {
      stop();
      now = Date.now();
      if (document.hidden) return;
      const controller = request = new AbortController();
      const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(5000)]);
      try {
        const response = await fetch(url, { headers, signal, cache: 'no-store' });
        if (controller.signal.aborted) return;
        if (response.status === 401 || response.status === 403) {
          quotas = undefined;
          quotaError = 'Commander access required';
        } else {
          if (!response.ok) throw Error();
          const next = limits(await response.json());
          if (controller.signal.aborted) return;
          quotas = next;
          quotaError = '';
        }
      } catch {
        if (controller.signal.aborted) return;
        quotaError = 'Tokens stale · refresh failed';
      }
      now = Date.now();
      timer = setTimeout(poll, 15000);
    }
    document.addEventListener('visibilitychange', poll);
    void poll();
    return () => { stop(); document.removeEventListener('visibilitychange', poll); };
  });
</script>

{#snippet evidence(m: Machine, cli: string)}
  {@const sample = quotas?.surveys.find(s => s.host === m.host && s.cli === cli && s.checked === m.checked_at)}
  {#if sample}
    {@const stale = quotaError || !sample.fresh || !m.fresh || elapsed(sample.at, now) || elapsed(sample.checked, now) || (sample.reset && sample.reset <= now)}
    <span class="sample" class:expired={!!stale} title={'Survey · ' + new Date(sample.at).toLocaleString()}>
      {stale ? 'Stale' : sample.positive ? 'OK' : 'Limit'} {new Date(sample.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false })}
    </span>
  {:else if quotas && m.agents.find(a => a.name === cli)?.availability === 'Fit'}
    <span class="sample">Unconfirmed</span>
  {/if}
{/snippet}

{#snippet tokens()}
  {#if quotaError}<Notice id="sidebar-quota-error" class="refresh tokens-line">{quotaError}</Notice>{/if}
  {#if quotas}
    <Limits snapshot={quotas} {now} failed={!!quotaError} />
  {:else if source && !quotaError}
    <p>Reading limits…</p>
  {:else if data.actor !== 'commander'}
    <p>Account limits require commander access.</p>
  {/if}
  {#if data.actor === 'commander'}
    <details bind:open={usage} ontoggle={e => { if (e.currentTarget.open && !full) whole?.(); }}>
      <summary>AC usage &amp; weekly change</summary>
      {#if usage}
        {#await import('./Usage.svelte') then module}
          <module.default {root} {token} {data} />
        {:catch}<Notice id="usage-unavailable" class="tokens-line">Usage unavailable.</Notice>{/await}
      {/if}
    </details>
  {/if}
{/snippet}

<div bind:this={panel} id="RailPanel" class="rail-row rail-panel" class:inventory={active === 'Machines'} hidden={!active}>
  {#if data.overlord || data.actor === 'commander'}
    <div class="display tokens"><Notice id="sidebar-tokens" tag="div">{@render tokens()}</Notice></div>
  {/if}
  {#if data.seat?.machines}
    <div class="display">{#if quotas && data.seat.machines.length}<p class="legend">Machine survey · quota status and time</p>{/if}
      <Machines evidence={source ? evidence : undefined} {data} {open} reach={`${root.replace(/\/$/, '')}/api/reach`} {token} /></div>
  {/if}
</div>

<style>
  .rail-panel { display: flex; flex-direction: column; flex: none; min-width: 0; background: var(--bg); border-bottom: 1px solid var(--line-strong); padding-top: var(--space-inset-top); max-height: min(40dvh, 420px); overflow: auto; }
  .rail-panel[hidden] { display: none; }
  .display { flex: none; min-width: 0; margin: 0; padding: 0; border-bottom: 1px solid var(--line); }
  .tokens details { padding: var(--g2) var(--g3); }
  .tokens summary { cursor: pointer; line-height: 20px; }
  .tokens p { margin: 0; padding: var(--g2) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .tokens :global(.tokens-line) { margin: 0; padding: var(--g2) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .inventory .tokens { order: 1; }
  .tokens :global(.refresh), .expired { color: var(--err); }
  .sample { font-size: var(--fs-tag); }
  .legend { margin: 0; padding: var(--g1) var(--g4); font: var(--fs-meta)/1.5 var(--mono); color: var(--dim); }
  .rail-panel :global(.quotas), .rail-panel :global(.machines) { padding-inline: var(--g4); }
  @media (max-width: 650px) {
    .rail-panel { max-height: min(50dvh, 400px); }
  }

</style>
