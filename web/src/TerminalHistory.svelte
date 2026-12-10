<script lang="ts">
  import type { PartitionSpan, Workspace } from './workspace.ts';
  type Entry = { sequence: number; id: string; session: string; input: number; digest: string; source_text: string | null; recorded_at: string; state: 'historical' | 'damaged'; spans: PartitionSpan[] };
  let { root, token, data, refresh }: { root: string; token: string; data: Workspace; refresh: number } = $props();
  let rows = $state<Entry[]>([]), before = $state<number | null>(null), error = $state(''), busy = $state(false);
  async function load(cursor: number | null, signal?: AbortSignal) {
    busy = true;
    try {
      const params = new URLSearchParams();
      if (cursor !== null) params.set('before', String(cursor));
      const response = await fetch(`${root.replace(/\/$/, '')}/api/terminal-partitions?${params}`, { headers: { Authorization: `Bearer ${token}` }, signal });
      if (!response.ok) throw new Error('history failed');
      const result = await response.json();
      rows = cursor === null ? result.matches : [...rows, ...result.matches]; before = result.next_before ?? null; error = '';
    } catch { if (!signal?.aborted) error = 'Retained interpretations could not be loaded.'; }
    finally { if (!signal?.aborted) busy = false; }
  }
  $effect(() => {
    if (data.actor !== 'commander') return;
    // Workspace state changes after a proposal lands, so the first page is refreshed.
    void refresh;
    const controller = new AbortController();
    void load(null, controller.signal);
    return () => controller.abort();
  });
  const part = (text: string, start: number, end: number) => new TextDecoder().decode(new TextEncoder().encode(text).slice(start, end));
</script>
{#if rows.length || error}
<section aria-label="Retained terminal interpretations">
  <h2>Retained interpretations</h2>
  <p>These are historical proposals. Sender, branch, work association and current source availability are unknown.</p>
  {#each rows as row (row.id)}
    <details>
      <summary>{row.recorded_at} · {row.source_text ? row.source_text.slice(0, 120) : 'Source bytes damaged'}</summary>
      <p>Session <code>{row.session}</code> · input {row.input} · proposal <code>{row.id}</code> · digest <code>{row.digest}</code></p>
      {#if row.source_text !== null}
        <p class="source">{row.source_text}</p>
        {#each row.spans as span}
          <p>“{part(row.source_text, span.start, span.end)}” · {span.kind}{#if span.reference} · destination <code>{span.reference}</code>{/if}{#if span.reason} · reason: {span.reason}{/if}</p>
        {/each}
      {:else}<p>Retained source bytes do not match their digest; the interpretation cannot be verified.</p>{/if}
    </details>
  {/each}
  {#if error}<p role="alert">{error}</p>{/if}
  {#if before !== null}<button disabled={busy} onclick={() => void load(before)}>Earlier interpretations</button>{/if}
</section>
{/if}
<style>
  section { color: var(--fg-muted); font-size: var(--fs-ui); overflow-wrap: anywhere; } h2 { margin: 8px 0 0; padding: 5px 10px; background: var(--row); font-size: var(--fs-ui); text-transform: uppercase; } p { padding: 0 10px; white-space: pre-wrap; } summary { padding: 5px 10px; cursor: pointer; } code { overflow-wrap: anywhere; }
</style>
