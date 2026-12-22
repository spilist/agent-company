<script lang="ts">
  import Notice from './Notice.svelte';
  import { onMount } from 'svelte';
  import { productOfThread, productOfWait } from './products.ts';
  import { actorName, addressOf, elapsed, isSettled, placeOf, threadTitle, type Workspace } from './workspace.ts';
  let { data, root, open, zoom, enter, repo = '' }: { data: Workspace; root: string; open: (thread: string) => void; zoom: (key: string) => void; enter: (slug: string) => void; repo?: string } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const waited = (since: string) => elapsed(since, clock);
  // A wait its goal's pulse already draws stays off this list while that goal's card is on the same
  // screen (the server marks `pulsed`; which cards are drawn follows the repository zoomed into).
  const carded = (mission: string) => data.goals.some(g => g.mission === mission && !isSettled(g) && (!repo || g.repository === repo));
  const moved = $derived((data.waiting ?? []).filter(w => w.kind === 'work' && w.pulsed && carded(w.mission) && (!repo || productOfWait(data, w) === repo)).length);
  type Row = { key: string; kind: 'owed' | 'needs' | 'work'; queued?: boolean; who: string; what: string; body: string | null; waiting: string | null; why: string | null; href: string | null; go: () => void | null };
  const owedRows = $derived.by((): Row[] => {
    return (data.owed_replies ?? []).flatMap(reply => {
      if (reply.goal_proposal) return [];
      const thread = data.threads.find(t => t.id === reply.thread);
      if (!thread) return [];
      if (repo && productOfThread(data, thread.id) !== repo) return [];
      return [{ key: `owed:${reply.comment}`, kind: 'owed' as const, who: reply.actor && reply.actor !== 'commander'
        ? `${actorName(data, reply.actor)} → ${actorName(data, reply.session)}`
        : actorName(data, reply.session), what: threadTitle(data, thread), body: reply.body, why: reply.body_preview ? 'Shortened here' : null, waiting: waited(reply.recorded_at), href: addressOf(data, root, placeOf(data, thread), thread.id), go: () => open(thread.id) }];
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
      if (wait.pulsed && carded(wait.mission)) continue;
      const place = `mission:${wait.mission}`;
      out.push({
        key: `work:${wait.task}`, kind: 'work', queued: wait.held || wait.queued, who: wait.held ? `On hold · judge ${who}` : wait.queued ? `Queue · judge ${who}` : who, what: wait.title,
        waiting: wait.since ? waited(wait.since) : null, body: null,
        why: wait.phase === 'waiting' ? wait.why || wait.standing : wait.standing,
        href: addressOf(data, root, place, wait.thread ?? ''),
        go: thread ? () => open(thread.id) : () => zoom(place),
      });
    }
    return out;
  });
</script>

{#if !data.waiting}
  <section class="waiting board-section" aria-label="Waiting"><Notice id="waiting-unavailable">Waiting list unavailable on this server.</Notice></section>
{:else if rows.length}
  <section class="waiting board-section" aria-label="Waiting">
    <p class="head section-title"><strong>Waiting</strong><span class="count">{rows.length}{#if moved}{` · ${moved} more under their goals`}{/if}</span></p>
    {#each rows as row (row.key)}
      {@const label = [row.who, row.what, row.waiting ? (row.queued ? `reported ${row.waiting} ago` : `Waiting ${row.waiting} ago`) : '(time not recorded)'].filter(Boolean).join(' · ')}
      <p class="row" data-kind={row.kind}>
        {#if row.href && row.go}<a href={row.href} onclick={e => { const go = row.go; if (go) inside(e, go); }}>{label} ↗</a>{:else}{label}{/if}
        {#if row.why}<span class="why">{row.why}</span>{/if}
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
        <span class="facts">{row.who} · {row.what} · Waiting {row.waiting}{row.why ? ` · ${row.why}` : ''} ↗</span>
      </a>
    {/each}
  </section>
{/if}

<style>
  .count { color: var(--dim); }
  .row { margin-top: var(--g2); padding: var(--g2) var(--g5); border-left: 3px solid var(--need); font-size: var(--fs-ui); color: var(--dim); overflow-wrap: anywhere; }
  .row a { color: inherit; text-decoration: none; }
  .why { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .owed-message { display: grid; gap: var(--g3); border-left: 3px solid var(--need); text-decoration: none; }
  .owed-message .facts { display: flex; flex-wrap: wrap; gap: 0 var(--g4); font-size: var(--fs-ui); color: var(--dim); }
  @media (max-width: 650px), (pointer: coarse) { .row { padding-top: var(--g6); padding-bottom: var(--g6); } }
</style>
