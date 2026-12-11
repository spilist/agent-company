<script lang="ts">
  import { onMount } from 'svelte';
  import { actorName, addressOf, placeOf, repositoryOf, threadTitle, type Workspace } from './workspace.ts';
  let { data, root, open, zoom, enter, repo = '' }: { data: Workspace; root: string; open: (thread: string) => void; zoom: (key: string) => void; enter: (slug: string) => void; repo?: string } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  function waited(since: string): string {
    const minutes = Math.max(0, Math.floor((clock - Date.parse(since)) / 60000));
    const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
    return days ? `${days}d ${hours}h` : hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
  }
  function resumeWho(taskId: string): string | null {
    const task = data.journal.tasks.find(t => t.id === taskId);
    if (!task) return null;
    const report = [...task.reports].reverse().find(r => r.resume_when);
    const text = report?.resume_when ?? '';
    if (!text) return null;
    const known = data.sessions.filter(s => text.includes(s.id) || text.includes(s.label)).sort((a, b) => text.indexOf(a.id) - text.indexOf(b.id));
    if (known[0]) return actorName(data, known[0].id);
    if (/\bmain\b|main이/.test(text)) {
      // The active bound session, not the first enrolled one; without a bound session we do not guess.
      const active = data.commissions.find(c => c.role === 'main' && !c.revoked_at)?.session;
      if (active) return actorName(data, active);
    }
    return null;
  }
  type Row = { key: string; kind: 'owed' | 'needs' | 'work'; who: string; what: string; body: string | null; waiting: string | null; why: string | null; href: string | null; go: () => void | null };
  const owedRows = $derived.by((): Row[] => {
    return (data.owed_replies ?? []).flatMap(reply => {
      const thread = data.threads.find(t => t.id === reply.thread);
      if (!thread) return [];
      if (repo && repositoryOf(data, placeOf(data, thread)) !== repo) return [];
      return [{ key: `owed:${reply.comment}`, kind: 'owed' as const, who: actorName(data, reply.session), what: threadTitle(data, thread), body: reply.body, waiting: waited(reply.recorded_at), why: null, href: addressOf(data, root, placeOf(data, thread), thread.id), go: () => open(thread.id) }];
    });
  });
  const rows = $derived.by((): Row[] => {
    // Genuine task waits only: reported waits for its judge, waiting waits for its resume subject.
    // Running and ready work is general status and stays in Goals.
    // One task gets one row: a task already covered by Decisions or a needs row is skipped,
    // and a reported task the viewer must judge keeps its work row (judge as next actor)
    // instead of a needs row that would name the worker.
    const decidedThreads = new Set((data.decisions ?? []).map(d => d.thread));
    const workWaits = new Map<string, { goal: string; work: (typeof data.goals)[number]['work'][number]; thread: (typeof data.threads)[number] | undefined }>();
    for (const goal of data.goals.filter(g => !g.closed && (!repo || g.repository === repo))) {
      for (const work of goal.work) {
        if (work.phase !== 'reported' && work.phase !== 'waiting') continue;
        if (work.standing === 'Complete') continue;
        const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === work.task);
        if (thread && decidedThreads.has(thread.id)) continue;
        workWaits.set(work.task, { goal: goal.mission, work, thread });
      }
    }
    const out: Row[] = [];
    for (const thread of data.threads.filter(t => t.status.needs_me)) {
      if (repo && repositoryOf(data, placeOf(data, thread)) !== repo) continue;
      if (thread.target.kind === 'task' && workWaits.has(thread.target.id)) continue;
      if (decidedThreads.has(thread.id)) continue;
      out.push({ key: `needs:${thread.id}`, kind: 'needs', who: actorName(data, data.actor), what: threadTitle(data, thread), body: null, waiting: null, why: null, href: addressOf(data, root, placeOf(data, thread), thread.id), go: () => open(thread.id) });
    }
    for (const { goal, work, thread } of workWaits.values()) {
      const who = work.phase === 'reported' ? actorName(data, work.judge) : (resumeWho(work.task) ?? 'Unassigned');
      out.push({
        key: `work:${work.task}`, kind: 'work',
        who, what: work.title, body: null, waiting: null, why: work.standing,
        href: addressOf(data, root, `mission:${goal}`, thread?.id ?? ''),
        go: thread ? () => open(thread.id) : () => zoom(`mission:${goal}`),
      });
    }
    return out;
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
{#if owedRows.length}
  <section class="waiting" aria-label="Messages waiting for a reply">
    <p class="head"><strong>Waiting for a reply</strong><span class="count">{owedRows.length}</span></p>
    {#each owedRows as row (row.key)}
      <a class="owed-message" data-owed={row.key.slice(5)} href={row.href} onclick={e => { const go = row.go; if (go) inside(e, go); }}>
        <span class="prose">{row.body}</span>
        <span class="facts">{row.who} · {row.what} · Waiting {row.waiting} ↗</span>
      </a>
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
  .owed-message { display: grid; gap: var(--g3); max-width: 720px; margin-top: 8px; padding: 10px 12px; border-left: 3px solid var(--need); background: var(--row); text-decoration: none; overflow-wrap: anywhere; }
  .owed-message .facts { display: flex; flex-wrap: wrap; gap: 0 var(--g4); font-size: var(--fs-ui); color: var(--dim); }
  @media (max-width: 650px), (pointer: coarse) { .row { padding-top: 13px; padding-bottom: 13px; } }
</style>
