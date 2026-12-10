<script lang="ts">
  import { onMount } from 'svelte';
  import PaneTree from '../../vendor/overlord/web/src/PaneTree.svelte';
  import { parseSessions, type Session, type Peer } from '../../vendor/overlord/web/src/protocol';
  let { endpoint, token, page }: { endpoint: string; token: string; page: string } = $props();
  let host = $state('');
  let sessions = $state<Session[]>([]);
  let error = $state('');
  const peer = $derived<Peer>({ name: host, url: page });
  const rows = $derived(sessions.map(s => ({ h: peer, s, live: !error })));
  onMount(() => {
    let stopped = false;
    async function refresh() {
      try {
        const response = await fetch(endpoint, { headers: { Authorization: `Bearer ${token}` }, signal: AbortSignal.timeout(5000) });
        if (!response.ok) throw new Error('unavailable');
        const data: unknown = await response.json();
        if (!data || typeof data !== 'object' || !('host' in data) || typeof data.host !== 'string') throw new Error('invalid response');
        const next = parseSessions(data).sessions;
        if (!stopped) { host = data.host; sessions = next; error = ''; }
      } catch { if (!stopped) error = 'Terminal list unavailable'; }
    }
    void refresh();
    const timer = setInterval(() => void refresh(), 5000);
    return () => { stopped = true; clearInterval(timer); };
  });
  function open(peer: Peer, pane: string) { location.href = `${page}/t/${encodeURIComponent(peer.name)}/${encodeURIComponent(pane.replace(/^%/, ''))}`; }
</script>
<section aria-label="Overlord terminals">
  <h2>Terminals</h2>
  {#if error}<p role="status">{error}</p>{/if}
  {#if host}<PaneTree {rows} peers={[peer]} knownHosts={new Set([host])} onlineHosts={new Set([host])} now={Date.now()} selected="" busy={false} readonly={true} onopen={open} onmove={async () => false} oncreate={() => {}} />{/if}
</section>
<style>h2 { margin: 12px 0 4px; font-size: var(--fs-ui); letter-spacing: .05em; text-transform: uppercase; color: var(--dim); } p { color: var(--dim); }</style>
