<script lang="ts">
  import Notice from './Notice.svelte';
  import { onMount } from 'svelte';
  import PaneTree from '../../vendor/overlord/web/src/PaneTree.svelte';
  import { isHostFailed, isHostOnline } from '../../vendor/overlord/web/src/host-state';
  import { parseSessions, type Session, type Peer } from '../../vendor/overlord/web/src/protocol';
  import type { Machine } from './workspace.ts';
  import { terminals } from './terminal.svelte.ts';
  let { endpoint, token, page, machines = [] }: { machines?: Machine[]; endpoint: string; token: string; page: string } = $props();
  // Overlord's own reading of a host: its last answered panes stay, and it fails after repeated misses, not one.
  type Host = { peer: Peer; sessions: Session[] | null; connected: boolean; fails: number; error: string | null };
  let hosts = $state<Host[]>([]);
  let error = $state('');
  const rows = $derived(hosts.flatMap(h => (h.sessions ?? []).map(s => ({ h: h.peer, s, live: isHostOnline(h) }))));
  const known = $derived(new Set(hosts.filter(h => h.sessions).map(h => h.peer.name)));
  const online = $derived(new Set(hosts.filter(isHostOnline).map(h => h.peer.name)));
  const survey = $derived(new Map(machines.filter(m => !m.local || m.checked_at != null).map(m => [m.host, m])));
  const live = $derived(new Map(hosts.map(h => [h.peer.name, h])));
  const peers = $derived([...new Set([...live.keys(), ...survey.keys()])].map(name => ({ name, url: page })));
  function status(name: string) {
    const host = live.get(name);
    if (!host?.sessions || isHostFailed(host)) return 'unavailable';
    const machine = survey.get(name);
    const ready = machine?.fresh && machine.agents.filter(a => a.availability === 'Fit').map(a => a.label);
    return ready && ready.length ? 'Ready · ' + ready.join(', ') : '';
  }
  const missed = (h: Host): Host => ({ ...h, fails: h.fails + 1, error: 'unavailable' });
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
      } catch { if (!stopped) { hosts = hosts.map(missed); error = 'Terminal list unavailable'; } }
      busy = false;
      if (!stopped && !document.hidden) timer = setTimeout(() => void refresh(), 5000);
    }
    const visible = () => void refresh();
    document.addEventListener('visibilitychange', visible);
    void refresh();
    return () => { stopped = true; clearTimeout(timer); document.removeEventListener('visibilitychange', visible); };
  });
  // The pane opens inside this page, named as the list names it, so the same number on two hosts stays apart.
  function open(peer: Peer, pane: string) {
    const row = rows.find(r => r.h.name === peer.name && r.s.pane === pane)?.s;
    terminals.open({ host: peer.name, pane, label: row ? [row.target, row.agent].filter(Boolean).join(' · ') : '' });
  }
</script>
<section aria-label="Overlord terminals">
  {#if error && !hosts.length}<Notice id="overlord-sessions-error">{error}</Notice>{/if}
  {#if peers.length}<PaneTree {rows} {peers} knownHosts={known} onlineHosts={online} now={Date.now()} selected={terminals.current && terminals.shown ? terminals.shown.host + terminals.shown.pane : ''} busy={false} readonly={true} onopen={open} onmove={async () => false} oncreate={() => {}}>
    {#snippet machineStats(peer: Peer)}{@const label = status(peer.name)}{#if label}<span class="summary" title={label}>{label}</span>{/if}{/snippet}
  </PaneTree>{/if}
</section>
<style>
  .summary { color: var(--dim); }
  section :global(.machine) { display: flex; flex-wrap: wrap; height: auto; min-height: 24px; }
  section :global(.machine h2) { mask-image: none; white-space: normal; overflow-wrap: anywhere; }
  section :global(.machine-stats) { display: block; margin-left: auto; }
  .summary { overflow-wrap: anywhere; font: 400 var(--fs-tag) var(--mono); }
  /* Overlord dims a host's last panes once it stops answering; ac does not load that stylesheet. */
  section :global(.tree-pane.row.stale) { opacity: 0.4; }
</style>
