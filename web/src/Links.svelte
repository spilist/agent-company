<script lang="ts">
  import { addressOf, fileLink, placeOf, type Workspace } from './workspace.ts';
  import SNAPSHOT from './company-stats.json';
  import PERF from './perf-history.json';
  let { data, root, zoom }: { data: Workspace; root: string; zoom: (key: string) => void } = $props();
  const groups = $derived.by(() => {
    const found = new Map<string, Workspace['links']>();
    for (const link of data.links ?? []) { const group = link.repository && link.group !== 'Whiteboards' ? `${link.group} · ${link.repository}` : link.group; found.set(group, [...found.get(group) ?? [], link]); }
    return [...found];
  });
  const href = (link: Workspace['links'][number]) => link.board ? addressOf(data, root, link.board) : link.page ? root + link.page : link.path ? fileLink(data, link.path, location.href) : undefined;
  const inside = (e: MouseEvent, link: Workspace['links'][number]) => { if (!link.board || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); zoom(link.board); };
  const stats = $derived(data.stats);
  const threadOf = (task: string) => data.threads.find(t => t.target.kind === 'task' && t.target.id === task);
  const taskHref = (task: string) => { const thread = threadOf(task); return thread ? addressOf(data, root, placeOf(data, thread), thread.id) : undefined; };
  const fmt = (seconds: number | null) => seconds === null ? 'no record' : seconds < 60 ? `${seconds}초` : seconds < 3600 ? `${Math.floor(seconds / 60)}분 ${seconds % 60}초` : `${Math.floor(seconds / 3600)}시간 ${Math.floor(seconds % 3600 / 60)}분`;
  const fmtMs = (ms: number | null) => ms === null ? 'no record' : ms < 1000 ? `${ms}ms` : `${(ms / 1000).toFixed(1)}s`;
  const perf = PERF as { samples?: { at: string; source: string; board_open_ms?: number | null; key_ms?: number | null; comment_ms?: number | null; verify_s?: number | null; ci_queue_s?: number | null; ci_run_s?: number | null; ci_n?: number | null; ci_ids?: number[] }[]; alerts?: { metric: string; now: number; prev_median: number; ratio: number; at: string; n_prev?: number }[]; prev_n?: number; prev_medians?: { board_open_ms?: number | null; key_ms?: number | null; comment_ms?: number | null; verify_s?: number | null; ci_queue_s?: number | null; ci_run_s?: number | null } | null };
  const retro = $derived(threadOf('ws-work-regroup-daily-retro-20261210'));
  const retroHref = $derived(retro ? addressOf(data, root, placeOf(data, retro), retro.id) : undefined);
  const prompts = $derived((data.links ?? []).filter(link => link.group === 'Prompts'));
  const wiki = $derived(data.wiki.publications.filter(p => p.head));
  const vocabulary = $derived((data.links ?? []).find(link => link.title === 'Company Vocabulary'));
  const openWaits = $derived((stats?.tasks ?? []).flatMap(task => task.sorties.slice(-1).filter(sortie => sortie.ended_by === 'wait').map(sortie => ({ task: task.task, sortie: sortie.sortie, reports: sortie.reports }))));
</script>
<section class="links" aria-label="Main links">
  <h1>Main links</h1>
  {#if data.repositories.some(r => r.checkout)}<p class="muted">Every address worth keeping, listed from the boards, each repository's documents and the wiki as they appear.</p>
  {:else}<p class="muted">This server maps no repository to a checkout, so no documents are listed; ~/.config/agent-company/repositories.json names them.</p>{/if}
  <section class="index" aria-label="Company index">
    <h2>Company index</h2>
    <p class="muted">Worker statistics come live from the journal in this snapshot. CI, code growth and host timers come from the {SNAPSHOT.date} snapshot, regenerated with <code>node web/scripts/company-stats.mjs</code>; each pull request, run, refresh commit and task names its source record, and task and report ids are journal records openable from their task thread. An absent record is shown as no record and never estimated.</p>
    {#if stats}
      <h3>Workers per task</h3>
      <p class="totals">{stats.totals.tasks} tasks · {stats.totals.sorties} workers · {stats.totals.delivered} reported · {stats.totals.waiting} waiting · {stats.totals.uncertain} uncertain · {stats.totals.without_report} without report · {stats.totals.partial_reports}/{stats.totals.delivered} partial · {stats.totals.wait_gaps} waits with a next worker</p>
      {#each stats.tasks as task (task.task)}
        <details class="task">
          <summary>{#if taskHref(task.task)}<a href={taskHref(task.task)} onclick={e => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); }}>{task.title}</a>{:else}{task.title}{/if}<span class="muted">{task.sorties.length} workers · {task.delivered} reported · {task.waiting} waiting · {task.without_report} without report{task.delivered ? ` · partial ${task.partial_reports.length}/${task.delivered}` : ''}{task.partial_reports.length ? ` · ${task.partial_reports.join(', ')}` : ''}</span></summary>
          {#each task.sorties as sortie (sortie.sortie)}
            <p class="item"><span><strong>{sortie.owner}</strong> · {sortie.sortie}</span><span>{sortie.claimed_at} → {sortie.reported_at ?? 'no record'} · {sortie.ended_by ? `ended by ${sortie.ended_by}` : 'no end record'} · {fmt(sortie.seconds)}</span></p>
          {/each}
        </details>
      {/each}
      <h3>Waiting for main</h3>
      {#if stats.gaps.length}
        {#each stats.gaps as gap (gap.task + gap.from_report)}
          {@const href = taskHref(gap.task)}
          <p class="item"><span>{#if href}<a href={href}>{gap.task}</a>{:else}{gap.task}{/if}</span><span>{gap.from_report} → {gap.to_sortie} · {fmt(gap.seconds)}</span></p>
        {/each}
      {:else}
        <p class="muted">No wait was followed by a next worker on the same task.</p>
      {/if}
      {#if openWaits.length}
        <p class="muted">{openWaits.length} wait{openWaits.length === 1 ? '' : 's'} still open, with no next worker yet: {openWaits.map(w => `${w.task} ${w.sortie}`).join(', ')}.</p>
      {/if}
      <h3>Tokens</h3>
      <p class="muted">기록 없음: the journal keeps no per-sortie token record, so token efficiency is not shown and not estimated.</p>
    {/if}
    <h3>Code growth</h3>
    <p class="muted">Weekly handwritten additions from git, {SNAPSHOT.date} snapshot.</p>
    {#each SNAPSHOT.growth.weeks as week (week.week)}
      <p class="item"><span>Week of {week.week}</span><span>+{week.added_handwritten} −{week.deleted_handwritten} handwritten lines · +{week.added_generated} generated</span></p>
    {/each}
    <p class="muted">Growth-gate totals on {SNAPSHOT.date} (<code>ac docs check --profile files --lengths docs</code>):</p>
    {#each SNAPSHOT.growth.totals_lines as line (line)}<p class="item"><span>{line.split(':')[0]}</span><span>{line.split(':')[1]?.trim()}</span></p>{/each}
    <p class="muted">{SNAPSHOT.growth.note}</p>
    <h3>9시 회고</h3>
    {#if retroHref}<p class="item"><a href={retroHref}>Daily retrospective task</a><span>The 9am post-it is not built yet; this task carries the daily 24-hour retrospective work.</span></p>
    {:else}<p class="muted">9시 회고: the daily 9am retrospective is not built yet and no task conversation exists here.</p>{/if}
    {#each wiki as p (p.id)}
      <p class="item"><span>{p.title}</span><span>{p.path}</span></p>
    {/each}
    <h3>Prompts</h3>
    {#if prompts.length}
      {#each prompts as link (link.group + link.title)}
        {@const target = href(link)}
        <p class="item">{#if target}<a href={target}>{link.title}</a>{:else}<span class="plain">{link.title}</span>{/if}<span>{link.text}</span></p>
      {/each}
    {:else}
      <p class="muted">No prompt skills were listed from a checkout.</p>
    {/if}
    <h3>Automatic devices</h3>
    <p class="muted">The company's own periodic devices, and this host's timer units as of {SNAPSHOT.date}.</p>
    {#each SNAPSHOT.devices as device (device.name)}
      <p class="item"><span>{device.name}</span><span>{device.note}</span></p>
    {/each}
    {#each SNAPSHOT.timers as timer (timer.name)}
      <p class="item"><span>{timer.name}</span><span>{timer.description ?? ''}{timer.schedule ? ` · ${timer.schedule}` : ''}</span></p>
    {/each}
    <p class="muted">Periodic schedules, live from the store: next due and last result, or uncertain when a run started but never finished.</p>
    {#if (data.schedules?.length ?? 0) > 0}
      {#each data.schedules ?? [] as entry (entry.device)}
        <p class="item"><span>{entry.device}</span><span>next {entry.next_due_at} · last {entry.last_finished_at ?? 'no record'} · {entry.last_result ?? 'no record'}{(entry.status === 'uncertain' ? ' · uncertain' : '')}</span></p>
      {/each}
    {:else}
      <p class="muted">No periodic schedule is recorded yet.</p>
    {/if}
    <h3>Organisation</h3>
    {#if vocabulary}
      {@const target = href(vocabulary)}
      <p class="item">{#if target}<a href={target}>{vocabulary.title}</a>{:else}<span class="plain">{vocabulary.title}</span>{/if}<span>{vocabulary.text}</span></p>
    {:else}
      <p class="muted">No organisation chart was listed from a checkout.</p>
    {/if}
    <h3>CI per pull request</h3>
    <p class="muted">{SNAPSHOT.scope} No revert commits exist in the range, so every pull request below has reverts 0; refresh counts are the merge-into-branch commits behind it.</p>
    {#each SNAPSHOT.ci as pr (pr.pr)}
      <details class="task">
        <summary><a href={pr.url}>PR #{pr.pr}</a> {pr.title}<span class="muted">{pr.state} · {pr.branch} · {pr.runs.length} runs · reverts 0 · {pr.refresh_commits.length} refresh commits</span></summary>
        {#each pr.runs as run (run.id)}
          <p class="item"><span><a href={run.url}>run {run.id}</a></span><span>{run.conclusion} · queue {fmt(run.queue_seconds)} · run {fmt(run.run_seconds)}</span></p>
        {/each}
        {#each pr.refresh_commits as commit (commit.commit)}
          <p class="item"><span><a href={commit.url}>refresh {commit.commit.slice(0, 7)}</a></span><span>{commit.at}</span></p>
        {/each}
      </details>
    {/each}
    <h3>Performance trend</h3>
    {#if (perf.samples?.length ?? 0) > 0}
      {@const latest = perf.samples!.at(-1)!}
      {@const pm = perf.prev_medians}
      <p class="muted">Felt speeds from installed-build captures; newest {latest.at}, source {latest.source}. Folded with <code>node web/scripts/perf-trend.mjs</code>. A median above 1.5 times its previous window is raised to main as an occurrence.</p>
      <p class="item"><span>Board open</span><span>{fmtMs(latest.board_open_ms ?? null)}{pm?.board_open_ms != null ? ` · prev median ${fmtMs(pm.board_open_ms)}` : ''}</span></p>
      <p class="item"><span>Key input visible</span><span>{fmtMs(latest.key_ms ?? null)}{pm?.key_ms != null ? ` · prev median ${fmtMs(pm.key_ms)}` : ''}</span></p>
      <p class="item"><span>Comment delivered</span><span>{fmtMs(latest.comment_ms ?? null)}{pm?.comment_ms != null ? ` · prev median ${fmtMs(pm.comment_ms)}` : ''}</span></p>
      <p class="item"><span>make verify wall</span><span>{fmt(latest.verify_s ?? null)}{pm?.verify_s != null ? ` · prev median ${fmt(pm.verify_s)}` : ''}</span></p>
      <p class="item"><span>CI queue and run medians</span><span>{fmt(latest.ci_queue_s ?? null)} · {fmt(latest.ci_run_s ?? null)}{latest.ci_n ? ` · ${latest.ci_n} runs` : ''}{pm ? ` · prev medians ${fmt(pm.ci_queue_s ?? null)} / ${fmt(pm.ci_run_s ?? null)}` : ''}{latest.ci_ids?.length ? ` · runs ${latest.ci_ids.join(', ')}` : ''}</span></p>
      {#if (perf.prev_n ?? 0) < 2}
        <p class="muted">No prev window yet (2 needed, have {perf.prev_n ?? 0}).</p>
      {/if}
      {#if (perf.alerts?.length ?? 0) > 0}
        {#each perf.alerts as alert (alert.metric)}
          <p class="item"><span>{alert.metric} regression</span><span>{alert.now} against a previous median of {alert.prev_median} ({alert.ratio}×) at {alert.at}</span></p>
        {/each}
      {:else}
        <p class="muted">No felt-speed median is above 1.5 times its previous window.</p>
      {/if}
    {:else}
      <p class="muted">No performance capture is recorded yet.</p>
    {/if}
  </section>
  {#each groups as [group, links] (group)}
    <h2>{group}</h2>
    {#each links as link (link.group + (link.board ?? link.page ?? link.path ?? link.title))}
      {@const target = href(link)}
      <p class="item">{#if target}<a href={target} onclick={e => inside(e, link)}>{link.title}</a>{:else}<span class="plain">{link.title}</span>{/if}<span>{link.text}</span></p>
    {/each}
  {/each}
</section>
<style>
  .links { padding-bottom: 24px; }
  h1 { font-size: var(--fs-title); margin: 4px 0; }
  h2 { margin: 18px 0 4px; font-size: var(--fs-read); letter-spacing: .03em; border-bottom: 1px solid var(--line); padding-bottom: 2px; }
  h3 { margin: 14px 0 0; font-size: var(--fs-ui); letter-spacing: .03em; }
  .totals { margin: 4px 0; font-size: var(--fs-ui); }
  .task summary { display: grid; grid-template-columns: minmax(0, 1fr); gap: 2px; padding: 4px 0; cursor: pointer; overflow-wrap: anywhere; }
  .task summary span { color: var(--dim); font-size: var(--fs-ui); }
  .item { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 2px 14px; margin: 0; padding: 3px 0; overflow-wrap: anywhere; }
  .item span { color: var(--dim); font-size: var(--fs-ui); }
  .plain { font-weight: 700; color: var(--fg) !important; font-size: inherit !important; }
  @media (max-width: 650px) { .item { grid-template-columns: 1fr; } }
</style>
