<script lang="ts">
  import { onMount } from 'svelte';
  import PaneTree from '../../vendor/overlord/web/src/PaneTree.svelte';
  import { isHostFailed, isHostOnline } from '../../vendor/overlord/web/src/host-state';
  import { parseSessions, type Session, type Peer } from '../../vendor/overlord/web/src/protocol';
  let { endpoint, token, page }: { endpoint: string; token: string; page: string } = $props();
  // Overlord's own reading of a host: its last answered panes stay, and it fails after repeated misses, not one.
  type Host = { peer: Peer; sessions: Session[] | null; connected: boolean; fails: number; error: string | null };
  let hosts = $state<Host[]>([]);
  let error = $state('');
  const rows = $derived(hosts.flatMap(h => (h.sessions ?? []).map(s => ({ h: h.peer, s, live: isHostOnline(h) }))));
  const known = $derived(new Set(hosts.filter(h => h.sessions).map(h => h.peer.name)));
  const online = $derived(new Set(hosts.filter(isHostOnline).map(h => h.peer.name)));
  const unavailable = $derived(new Set(hosts.filter(h => !h.sessions || isHostFailed(h)).map(h => h.peer.name)));
  const missed = (h: Host): Host => ({ ...h, fails: h.fails + 1, error: 'unavailable' });
  // Opening a terminal aborts the request in flight; that is not an outage.
  let leaving = false;
  onMount(() => {
    let stopped = false, busy = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    async function refresh() {
      clearTimeout(timer); timer = undefined;
      if (stopped || busy || document.hidden) return;
      busy = true;
      try {
        const response = await fetch(endpoint, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(5000) });
        if (!response.ok) throw new Error('unavailable');
        const data: unknown = await response.json();
        if (!data || typeof data !== 'object' || !('hosts' in data) || !Array.isArray(data.hosts)) throw new Error('invalid response');
        const next = data.hosts.flatMap((h: unknown): Host[] => {
          if (!h || typeof h !== 'object' || !('name' in h) || typeof h.name !== 'string' || !h.name) return [];
          const before = hosts.find(old => old.peer.name === h.name) ?? { peer: { name: h.name, url: page }, sessions: null, connected: false, fails: 0, error: null };
          return ['sessions' in h && Array.isArray(h.sessions) ? { ...before, sessions: parseSessions(h).sessions, connected: true, fails: 0, error: null } : missed(before)];
        });
        if (!stopped) { hosts = next; error = ''; }
      } catch { if (!stopped && !leaving) { hosts = hosts.map(missed); error = 'Terminal list unavailable'; } }
      busy = false;
      if (!stopped && !document.hidden) timer = setTimeout(() => void refresh(), 5000);
    }
    const visible = () => void refresh();
    const returned = () => { leaving = false; void refresh(); };
    document.addEventListener('visibilitychange', visible);
    addEventListener('pageshow', returned);
    void refresh();
    return () => { stopped = true; clearTimeout(timer); document.removeEventListener('visibilitychange', visible); removeEventListener('pageshow', returned); };
  });
  function open(peer: Peer, pane: string) { leaving = true; location.href = `${page}/t/${encodeURIComponent(peer.name)}/${encodeURIComponent(pane.replace(/^%/, ''))}?from=${encodeURIComponent(location.origin + location.pathname)}`; }
</script>
<section aria-label="Overlord terminals">
  {#if error && !hosts.length}<p role="status">{error}</p>{/if}
  {#if hosts.length}<PaneTree {rows} peers={hosts.map(h => h.peer)} knownHosts={known} onlineHosts={online} now={Date.now()} selected="" busy={false} readonly={true} onopen={open} onmove={async () => false} oncreate={() => {}}>
    {#snippet machineStats(peer: Peer)}{#if unavailable.has(peer.name)}<span class="unavailable">unavailable</span>{/if}{/snippet}
  </PaneTree>{/if}
</section>
<style>
  p, .unavailable { color: var(--dim); }
  .unavailable { grid-column: 1 / -1; justify-self: end; font: 400 var(--fs-tag) var(--mono); }
  /* Overlord dims a host's last panes once it stops answering; ac does not load that stylesheet. */
  section :global(.tree-pane.row.stale) { opacity: 0.4; }
</style>
