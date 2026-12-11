<script lang="ts">
  import { onMount } from 'svelte';
  import { actorName, addressOf, placeOf, threadTitle, type Workspace } from './workspace.ts';
  let { data, root, open, zoom, enter, repo = '' }: { data: Workspace; root: string; open: (thread: string) => void; zoom: (key: string) => void; enter: (slug: string) => void; repo?: string } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  function waited(since: string): string {
    const minutes = Math.max(0, Math.floor((clock - Date.parse(since)) / 60000));
    const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
    return days ? `${days}d ${hours}h` : hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
  }
  type Row = { key: string; kind: 'decision' | 'owed' | 'needs' | 'work'; who: string; what: string; waiting: string | null; why: string | null; href: string | null; go: () => void | null };
  const rows = $derived.by((): Row[] => {
    const dated: { at: string; row: Row }[] = [];
    const undated: Row[] = [];
    const inScope = (target: { repository?: string } | null) => !repo || !target?.repository || target.repository === repo;
    for (const listed of data.decisions ?? []) {
      const question = data.questions.find(q => q.id === listed.question);
      const thread = data.threads.find(t => t.id === listed.thread);
      if (!question || !thread) continue;
      if (!inScope(listed as { repository?: string })) continue;
      dated.push({
        at: question.recorded_at,
        row: { key: `decision:${question.id}`, kind: 'decision', who: 'Commander to decide', what: threadTitle(data, thread), waiting: waited(question.recorded_at), why: null, href: addressOf(data, root, placeOf(data, thread), thread.id), go: () => open(thread.id) },
      });
    }
    for (const reply of data.owed_replies ?? []) {
      const thread = data.threads.find(t => t.id === reply.thread);
      if (!thread) continue;
      dated.push({
        at: reply.recorded_at,
        row: { key: `owed:${reply.comment}`, kind: 'owed', who: actorName(data, reply.session), what: threadTitle(data, thread), waiting: waited(reply.recorded_at), why: null, href: addressOf(data, root, placeOf(data, thread), thread.id), go: () => open(thread.id) },
      });
    }
    // Oldest waiting first (largest waited age on top); rows with no source time go after, named as such.
    dated.sort((a, b) => a.at.localeCompare(b.at));
    for (const d of dated) undated.push(d.row);
    for (const thread of data.threads.filter(t => t.status.needs_me)) {
      undated.push({ key: `needs:${thread.id}`, kind: 'needs', who: thread.session ? actorName(data, thread.session) : 'Unassigned', what: threadTitle(data, thread), waiting: null, why: null, href: addressOf(data, root, placeOf(data, thread), thread.id), go: () => open(thread.id) });
    }
    for (const goal of data.goals.filter(g => !g.closed && (!repo || g.repository === repo))) {
      for (const work of goal.work.filter(w => w.standing !== 'Complete')) {
        const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === work.task);
        undated.push({
          key: `work:${work.task}`, kind: 'work',
          who: thread?.session ? actorName(data, thread.session) : actorName(data, work.judge),
          what: work.title, waiting: null, why: work.standing,
          href: addressOf(data, root, `mission:${goal.mission}`, thread?.id ?? ''),
          go: thread ? () => open(thread.id) : () => zoom(`mission:${goal.mission}`),
        });
      }
    }
    return undated;
  });
</script>

{#if rows.length}
  <section class="waiting" aria-label="Waiting">
    <p class="head"><strong>Waiting</strong><span class="count">{rows.length}</span></p>
    {#each rows as row (row.key)}
      <p class="row" data-kind={row.kind}>
        {#if row.href && row.go}<a href={row.href} onclick={e => { const go = row.go; if (go) inside(e, go); }}>{row.who} · {row.what}{#if row.waiting} · Waiting {row.waiting}{:else if row.why} · {row.why} · (time not recorded){:else} · (time not recorded){/if} ↗</a>{:else}{row.who} · {row.what}{#if row.waiting} · Waiting {row.waiting}{:else if row.why} · {row.why} · (time not recorded){:else} · (time not recorded){/if}{/if}
      </p>
    {/each}
  </section>
{/if}

<style>
  .waiting { padding: 10px 0; border-bottom: 1px solid var(--line); font-size: var(--fs-body); }
  .head { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g5); margin: 0 0 6px; }
  strong { font-size: var(--fs-read); letter-spacing: .03em; }
  .count { color: var(--dim); }
  .row { max-width: 720px; margin-top: 6px; padding: 6px 12px; border-left: 3px solid var(--need); font-size: var(--fs-ui); color: var(--dim); overflow-wrap: anywhere; }
  .row a { color: inherit; text-decoration: none; }
  @media (max-width: 650px), (pointer: coarse) { .row { padding-top: 13px; padding-bottom: 13px; } }
</style>
