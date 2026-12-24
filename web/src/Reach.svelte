<script lang="ts">
  import Notice from './Notice.svelte';
  let { host, version, reach, token }: { host: string; version: string; reach: string; token: string } = $props();
  type Pane = { pane: string; agent: string; state: string; sessions?: string[]; input?: boolean; receiver?: string; problem?: string; missing?: string[] };
  type Kept = { ok: boolean; problem: string | null; at: number; age_seconds: number; act?: string; reason?: string; task?: string };
  type Reading = { at: number; reached?: boolean; error?: string | null; strangers?: Pane[]; request?: Kept | null; refusal?: Kept | null; problem?: string; failed?: { at: number; problem: string } };
  let reading = $state<Reading>();
  const stamp = (at: number) => new Date(at).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  const url = $derived(`${reach}?host=${encodeURIComponent(host)}`), bearer = $derived(token), key = $derived(version);
  $effect(() => {
    void key;
    const from = url, headers = { Authorization: `Bearer ${bearer}` };
    let stopped = false;
    let busy = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let limit: ReturnType<typeof setTimeout> | undefined;
    let one: AbortController | undefined;
    async function read() {
      clearTimeout(timer);
      if (stopped || busy || document.hidden) return;
      busy = true;
      one = new AbortController();
      limit = setTimeout(() => one?.abort(), 10000);
      let next: Reading;
      try {
        const response = await fetch(from, { headers, signal: one.signal });
        const body = await response.json().catch(() => null);
        const row = body?.hosts?.[0];
        next = !response.ok || !row ? { at: Date.now(), problem: body?.problem ?? body?.error ?? 'The reading failed.' }
          : { at: Date.now(), reached: row.reached, error: row.error, request: row.settings?.peer_request, refusal: row.settings?.peer_refusal, strangers: (row.panes ?? []).filter((p: Pane) => p.missing || (p.sessions?.length && !p.input)) };
      } catch { next = { at: Date.now(), problem: 'The reading failed.' }; }
      clearTimeout(limit);
      busy = false;
      if (stopped) return;
      reading = next.problem && reading && !reading.problem ? { ...reading, request: undefined, refusal: undefined, failed: { at: next.at, problem: next.problem } } : next;
      timer = setTimeout(() => void read(), 30000);
    }
    const visible = () => void read();
    document.addEventListener('visibilitychange', visible);
    void read();
    return () => { stopped = true; clearTimeout(timer); clearTimeout(limit); one?.abort(); document.removeEventListener('visibilitychange', visible); };
  });
</script>

{#if reading}
  <div aria-label="Sessions ac cannot reach">
    {#if reading.failed}<Notice id="machines-stale" class="machine-line line-stale">A later reading at {stamp(reading.failed.at)} failed: {reading.failed.problem} The sessions below were read before it, and what its worker loop last asked is not shown.</Notice>{/if}
    {#if reading.problem}<Notice id="machines-pane-problem" class="machine-line line-stale">{reading.problem}</Notice>
    {:else if !reading.reached}<Notice id="machines-pane-problem" class="machine-line line-stale">Overlord on this machine did not answer{reading.error ? ': ' + reading.error : ''}. Its sessions are unknown.</Notice>
    {:else if !reading.strangers?.length}<p>ac can reach every agent session Overlord shows here.</p>
    {:else}
      <p>ac sends these sessions nothing:</p>
      {#each reading.strangers as p (p.pane)}
        <details><summary>{p.agent} · {p.pane} · {p.state} · {p.sessions?.length ? 'registered as ' + p.sessions.join(', ') + ', ' + p.receiver : 'not registered'}</summary>{#each p.missing ?? [p.problem ?? p.receiver] as line}<Notice id="machines-pane-problem" class="machine-line">{line}</Notice>{/each}</details>
      {/each}
    {/if}
    {#if reading.request && !reading.request.ok}<Notice id="machines-pane-problem" class="machine-line line-stale">Its worker loop's last request at {stamp(reading.request.at)} failed: {reading.request.problem}</Notice>
    {:else if reading.request && reading.request.act}<p>Its worker loop's last request at {stamp(reading.request.at)}: {reading.request.act}{#if reading.request.reason} · {reading.request.reason}{/if}{#if reading.request.task} · {reading.request.task}{/if}</p>{/if}
    {#if reading.request && reading.request.ok && reading.request.age_seconds > 120 && !(reading.refusal && reading.refusal.age_seconds <= 120 && reading.refusal.at > reading.request.at)}<Notice id="machines-stale" class="machine-line line-stale">Its worker loop last asked the controller at {stamp(reading.request.at)}. A machine whose slots are all busy, or whose network is held, does not ask, so this alone does not show that it stopped.</Notice>{/if}
    {#if reading.refusal && reading.refusal.age_seconds <= 120}<Notice id="machines-pane-problem" class="machine-line line-stale">The controller refused one of its workers at {stamp(reading.refusal.at)}: {reading.refusal.problem}</Notice>{/if}
    <p>Read {stamp(reading.at)}</p>
  </div>
{/if}

<style>
  div, details { display: grid; gap: var(--g1); }
  p { margin: 0; }
  summary { cursor: pointer; }
</style>
