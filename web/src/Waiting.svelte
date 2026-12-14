<script lang="ts">
  import { onMount } from 'svelte';
  import { productOfThread, productOfWait } from './products.ts';
  import { actorName, addressOf, latestReport, placeOf, threadTitle, type Workspace } from './workspace.ts';
  let { data, root, open, zoom, enter, repo = '' }: { data: Workspace; root: string; open: (thread: string) => void; zoom: (key: string) => void; enter: (slug: string) => void; repo?: string } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  function waited(since: string): string {
    const minutes = Math.max(0, Math.floor((clock - Date.parse(since)) / 60000));
    const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
    return days ? `${days}d ${hours}h` : hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
  }
  type Row = { key: string; kind: 'owed' | 'needs' | 'work'; who: string; what: string; body: string | null; waiting: string | null; why: string | null; href: string | null; go: () => void | null };
  const owedRows = $derived.by((): Row[] => {
    return (data.owed_replies ?? []).flatMap(reply => {
      const thread = data.threads.find(t => t.id === reply.thread);
      if (!thread) return [];
      if (repo && productOfThread(data, thread.id) !== repo) return [];
      return [{ key: `owed:${reply.comment}`, kind: 'owed' as const, who: reply.actor && reply.actor !== 'commander'
        ? `${actorName(data, reply.actor)} → ${actorName(data, reply.session)}`
        : actorName(data, reply.session), what: threadTitle(data, thread), body: reply.body, waiting: waited(reply.recorded_at), why: null, href: addressOf(data, root, placeOf(data, thread), thread.id), go: () => open(thread.id) }];
    });
  });
  const rows = $derived.by((): Row[] => {
    const out: Row[] = [];
    for (const wait of data.waiting ?? []) {
      const thread = data.threads.find(t => t.id === wait.thread);
      const who = wait.session ? actorName(data, wait.session) : 'Unassigned';
      if (wait.kind === 'needs') {
        if (!thread) continue;
        const place = placeOf(data, thread);
        if (repo && productOfWait(data, wait) !== repo) continue;
        out.push({ key: `needs:${thread.id}`, kind: 'needs', who, what: threadTitle(data, thread), body: null, waiting: null, why: null, href: addressOf(data, root, place, thread.id), go: () => open(thread.id) });
        continue;
      }
      // A product lists the rows of the work that runs in it, as its card on the company board counts them.
      if (repo && productOfWait(data, wait) !== repo) continue;
      const place = `mission:${wait.mission}`;
      const report = latestReport(data, wait.task);
      out.push({
        key: `work:${wait.task}`, kind: 'work', who, what: wait.title,
        waiting: report ? waited(report.recorded_at) : null, body: null,
        why: wait.phase === 'waiting' ? report?.resume_when || wait.standing : wait.standing,
        href: addressOf(data, root, place, wait.thread ?? ''),
        go: thread ? () => open(thread.id) : () => zoom(place),
      });
    }
    return out;
  });
</script>

{#if !data.waiting}
  <section class="waiting board-section" aria-label="Waiting"><p>Waiting list unavailable on this server.</p></section>
{:else if rows.length}
  <section class="waiting board-section" aria-label="Waiting">
    <p class="head section-title"><strong>Waiting</strong><span class="count">{rows.length}</span></p>
    {#each rows as row (row.key)}
      {@const label = [row.who, row.what, row.why, row.waiting ? `Waiting ${row.waiting}` : '(time not recorded)'].filter(Boolean).join(' · ')}
      <p class="row" data-kind={row.kind}>
        {#if row.href && row.go}<a href={row.href} onclick={e => { const go = row.go; if (go) inside(e, go); }}>{label} ↗</a>{:else}{label}{/if}
      </p>
    {/each}
  </section>
{/if}
{#if owedRows.length}
  <section class="waiting board-section" aria-label="Messages waiting for a reply">
    <p class="head section-title"><strong>Waiting for a reply</strong><span class="count">{owedRows.length}</span></p>
    {#each owedRows as row (row.key)}
      <a class="owed-message board-card" data-owed={row.key.slice(5)} href={row.href} onclick={e => { const go = row.go; if (go) inside(e, go); }}>
        <span class="prose">{row.body}</span>
        <span class="facts">{row.who} · {row.what} · Waiting {row.waiting} ↗</span>
      </a>
    {/each}
  </section>
{/if}

<style>
  .count { color: var(--dim); }
  .row { margin-top: var(--g2); padding: var(--g2) var(--g5); border-left: 3px solid var(--need); font-size: var(--fs-ui); color: var(--dim); overflow-wrap: anywhere; }
  .row a { color: inherit; text-decoration: none; }
  .owed-message { display: grid; gap: var(--g3); border-left: 3px solid var(--need); text-decoration: none; }
  .owed-message .facts { display: flex; flex-wrap: wrap; gap: 0 var(--g4); font-size: var(--fs-ui); color: var(--dim); }
  @media (max-width: 650px), (pointer: coarse) { .row { padding-top: var(--g6); padding-bottom: var(--g6); } }
</style>
