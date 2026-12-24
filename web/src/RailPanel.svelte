<script lang="ts">
  import Capacity from './Capacity.svelte';
  import Notice from './Notice.svelte';
  import Reach from './Reach.svelte';
  import { parseSessions, type Session } from '../../vendor/overlord/web/src/protocol';
  import { limits, type Limits } from './limits.ts';
  import { isFirst, type First, type Workspace } from './workspace.ts';
  let { data, root, token, open, active, whole }: {
    data: First | Workspace; root: string; token: string;
    open: (thread: string) => void; active: boolean; whole?: () => void;
  } = $props();
  const full = $derived(isFirst(data) || data.scope ? undefined : data);
  let quotas = $state<Limits>();
  let sessions = $state.raw<ReadonlyMap<string, Session[] | null>>();
  let usage = $state(false);
  let quotaError = $state('');
  let now = $state(Date.now());
  let panel: HTMLDivElement;
  const api = $derived(root.replace(/\/$/, '') + '/api/');
  const source = $derived(data.actor === 'commander' && data.overlord);
  $effect(() => {
    quotas = undefined;
    sessions = undefined;
    quotaError = '';
    if (!active) return;
    panel.scrollTop = 0;
    if (!source) return;
    const base = api, headers = { Authorization: 'Bearer ' + token };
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
      const ask = (path: string) => fetch(base + path, { headers, signal: AbortSignal.any([controller.signal, AbortSignal.timeout(5000)]), cache: 'no-store' });
      const terminals = ask('sidebar').then(async response => {
        const { hosts } = await response.json() as { hosts: { name: string; sessions: unknown }[] };
        return new Map(hosts.map(h => [h.name, h.sessions ? parseSessions(h).sessions : null]));
      }).catch(() => new Map<string, null>());
      try {
        const response = await ask('quotas');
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
        quotaError = 'Could not refresh the accounts';
      }
      now = Date.now();
      const seen = await terminals;
      if (controller.signal.aborted) return;
      sessions = seen;
      timer = setTimeout(poll, 15000);
    }
    document.addEventListener('visibilitychange', poll);
    void poll();
    return () => { stop(); document.removeEventListener('visibilitychange', poll); };
  });
</script>

<div bind:this={panel} id="RailPanel" class="rail-row rail-panel" hidden={!active}>
  {#if quotaError}<Notice id="sidebar-quota-error" class="line">{quotaError}</Notice>
  {:else if source && !quotas}<p class="line">Reading accounts…</p>
  {:else if data.actor !== 'commander'}<p class="line">Accounts require commander access.</p>{/if}
  {#if active}
    <Capacity {data} limits={quotas} {sessions} {now} failed={!!quotaError} {open}>
      {#snippet reach(m)}{#if data.actor === 'commander'}<Reach host={m.host} version={`${m.checked_at}|${data.seat?.version}`} reach={api + 'reach'} {token} />{/if}{/snippet}
    </Capacity>
  {/if}
  {#if data.actor === 'commander'}
    <details bind:open={usage} ontoggle={e => { if (e.currentTarget.open && !full) whole?.(); }}>
      <summary>AC usage &amp; weekly change</summary>
      {#if usage}
        {#await import('./Usage.svelte') then module}
          <module.default {root} {token} {data} />
        {:catch}<Notice id="usage-unavailable" class="line">Usage unavailable.</Notice>{/await}
      {/if}
    </details>
  {/if}
</div>

<style>
  .rail-panel { flex: none; min-width: 0; background: var(--bg); border-bottom: 1px solid var(--line-strong); padding-top: var(--space-inset-top); max-height: min(50dvh, 460px); overflow: auto; }
  @media (max-width: 650px) { .rail-panel { max-height: min(60dvh, 520px); } }
  .rail-panel[hidden] { display: none; }
  .rail-panel :global(.line) { margin: 0; }
  p, .rail-panel > :global(.notice-item), .rail-panel > details { padding: var(--g2) var(--g4); font-size: var(--fs-ui); line-height: 1.5; color: var(--dim); }
  summary { cursor: pointer; }
</style>
