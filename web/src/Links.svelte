<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { beforeNavigate, snapshot } from '$app/navigation';
  import { addressOf, fileLink, placeOf, type WaitHeld, type Workspace } from './workspace.ts';
  import { documentAddress, documentPathOf } from './readerLinks.ts';
  import Publications from './Publications.svelte';
  import { browserTimings } from './browserTimings.svelte.ts';
  import { clockedStats } from './statsView.svelte.ts';
  import { openLists, reopen } from './release.svelte.ts';
  import SNAPSHOT from './company-stats.json';
  const GITHUB = 'https://github.com/spilist/agent-company';
  import Notice from './Notice.svelte';
  let { data, root, endpoint, token, zoom, read }: { read: (href: string, from: HTMLElement) => void; data: Workspace; root: string; endpoint: string; token: string; zoom: (key: string) => void } = $props();
  const clocked = clockedStats(() => ({ endpoint, token, actor: data.actor }));
  onMount(() => clocked.start());
  const stats = $derived(clocked.stats);
  const timings = browserTimings();
  type Folder = { children: Map<string, Folder>; files: { name: string; target?: string; text: string }[] };
  function folder(parent: Map<string, Folder>, name: string) {
    if (!parent.has(name)) parent.set(name, { children: new Map(), files: [] });
    return parent.get(name)!;
  }
  const groups = $derived.by(() => {
    const found = new Map<string, Workspace['links']>();
    const folders = new Map<string, Folder>();
    for (const link of data.links ?? []) {
      const path = documentPathOf(link);
      if (path && link.repository) {
        const [base, ...parts] = path.split('/');
        const name = parts.pop()!;
        let parent = folder(folders, link.repository + ' / ' + base);
        for (const part of parts) parent = folder(parent.children, part);
        const target = documentAddress(data, root, link.repository, path) ?? href(link);
        parent.files.push({ name, target, text: link.text });
        continue;
      }
      const group = link.repository && link.group !== 'Whiteboards' ? `${link.group} · ${link.repository}` : link.group;
      if (!found.has(group)) found.set(group, []);
      found.get(group)!.push(link);
    }
    const wiki = found.get('Wiki') ?? [];
    found.delete('Wiki');
    return { wiki, folders, others: [...found] };
  });
  const href = (link: Workspace['links'][number]) => link.board ? addressOf(data, root, link.board) : link.page ? root + link.page : link.path ? fileLink(data, link.path, location.href) : undefined;
  const inside = (e: MouseEvent, link: Workspace['links'][number]) => { if (!link.board || e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); zoom(link.board); };
  let reading: HTMLElement, section: HTMLElement;
  // Back may load the page again, so a saved visit also keeps the lists open when the page was left.
  type Visit = { actor: string; href: string; open?: ReturnType<typeof openLists> };
  let opened: Visit | undefined;
  // SvelteKit reports same-tab activation, including pointer clicks that never focus the link.
  beforeNavigate(navigation => {
    if (navigation.type !== 'link') return;
    const target = navigation.event.target;
    const link = target instanceof Element && target.closest('a');
    const href = link && reading.contains(link) && link.getAttribute('href');
    opened = href ? { actor: data.actor, href } : undefined;
  });
  function documentClick(e: MouseEvent & { currentTarget: HTMLAnchorElement }) {
    const link = e.currentTarget;
    if (e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey ||
        link.origin !== location.origin || link.pathname !== root || new URLSearchParams(link.search).get('read') !== 'file') return;
    e.preventDefault();
    read(link.href, link);
  }
  function restore(visit?: Visit) {
    opened = undefined;
    if (!visit || visit.actor !== data.actor) return;
    reopen(section, visit.open);
    const file = reading.querySelector<HTMLAnchorElement>(`a[href="${CSS.escape(visit.href)}"]`);
    if (!file) return;
    // Forward can leave this list again without another click.
    opened = { actor: visit.actor, href: visit.href };
    for (let parent = file.closest('details'); parent; parent = parent.parentElement?.closest('details') ?? null) parent.open = true;
    file.focus({ preventScroll: true });
    file.scrollIntoView({ block: 'center' });
  }
  snapshot({ id: 'document', capture: () => opened && { ...opened, open: openLists(section) }, restore });
  const perf = $derived(data.perf);
  const threadOf = (task: string) => data.threads.find(t => t.target.kind === 'task' && t.target.id === task);
  const taskHref = (task: string) => { const thread = threadOf(task); return thread ? addressOf(data, root, placeOf(data, thread), thread.id) : undefined; };
  const fmt = (seconds: number | null) => seconds === null ? 'no record' : seconds < 60 ? `${seconds}s` : seconds < 3600 ? `${Math.floor(seconds / 60)}m ${seconds % 60}s` : `${Math.floor(seconds / 3600)}h ${Math.floor(seconds % 3600 / 60)}m`;
  const retro = $derived(threadOf('ws-work-regroup-daily-retro-20261210'));
  const retroHref = $derived(retro ? addressOf(data, root, placeOf(data, retro), retro.id) : undefined);
  const prompts = $derived((data.links ?? []).filter(link => link.group === 'Prompts'));
  const vocabulary = $derived((data.links ?? []).find(link => link.title === 'Company Vocabulary'));
  const week = $derived(stats?.week);
  const ends: Record<string, string> = { running: 'next worker', reported: 'same worker reported', accepted: 'accepted without a worker', cancelled: 'cancelled', open: 'still open' };
  const holders = (held: WaitHeld) => ([['commander', held.commander], ['main', held.main], ['released', held.released], ['no record', held.unattributed]] as const).filter(([, s]) => s > 0).map(([who, s]) => `${who} ${fmt(s)}`).join(' · ');
</script>
<svelte:window onpageshow={event => { if (event.persisted) restore(opened); }} />
<section class="links" aria-label="Links" data-keep-open bind:this={section}>
  <h1>Links</h1>
  <nav aria-label="Reading" data-sveltekit-reload bind:this={reading}>
    <details open>
      <summary>Wiki</summary>
      <Publications {data} {root} links={groups.wiki} />
    </details>
    <details>
      <summary>Documents</summary>
      {#snippet branch(label: string, node: Folder, expanded = false)}
        <!-- Open only when first drawn: a refresh redraws the label and must not fold what the reader opened. -->
        <details {@attach details => { details.open = untrack(() => expanded); }}>
          <summary>{label}</summary>
          <div class="children">
            {#each node.children as [name, child] (name)}
              {@render branch(name, child)}
            {/each}
            {#each node.files as { name, target, text } (name)}
              {#if target}
                <a onclick={documentClick} class="document" href={target} aria-label={name} title={text}><u>{name}</u><span>{text}</span></a>
              {:else}
                <p class="document" title={text}><strong>{name}</strong><span>{text}</span></p>
              {/if}
            {/each}
          </div>
        </details>
      {/snippet}
      {#each groups.folders as [label, node] (label)}
        {@render branch(label, node, groups.folders.size === 1)}
      {:else}
        <p class="muted">{data.repositories.some(r => r.checkout) ? 'No documents listed.' : 'No repository checkout is available for documents.'}</p>
      {/each}
    </details>
  </nav>
  <h2>Other links</h2>
  {#each groups.others as [group, links] (group)}
    <details class="group">
      <summary>{group}</summary>
      {#each links as link (link.group + (link.board ?? link.page ?? link.path ?? link.title))}
        {@const target = href(link)}
        <p class="item">{#if target}<a href={target} onclick={e => inside(e, link)}>{link.title}</a>{:else}<span class="plain">{link.title}</span>{/if}<span>{link.text}</span></p>
      {/each}
    </details>
  {/each}
  <details class="group" ontoggle={e => { if (e.currentTarget.open) timings?.flush(); }}>
    <summary>Company index</summary>
    <section aria-label="Company index">
    <section aria-label="Install timings">
    <h3>State build</h3>
    <p class="totals" class:regression={perf?.level === 'attention'}>
      {#if perf?.ratio != null && !perf.stale}
        {perf.level === 'attention' ? 'Regression' : 'State build'} · {perf.ratio.toFixed(2)}× the previous install
      {:else}
        {perf?.summary ?? 'State build unknown · no record'}
      {/if}
    </p>
    {#if perf?.history?.length}
      <table aria-label="Recent installs">
        <thead><tr><th>Install</th><th>State ms</th><th>Local</th><th>Queue</th><th>CI run</th></tr></thead>
        <tbody>
          {#each perf.history as sample}
            {@const date = new Date(sample.at * 1000).toJSON()}
            <tr>
              <th scope="row"><code title={sample.rev}>{sample.rev.slice(0, 7)}</code>{#if date}<time datetime={date} title={date}>{date.slice(5, 16).replace('T', ' ')}</time>{/if}</th>
              <td>{sample.ms.toFixed(1)}</td>
              <td>{sample.local_ms == null ? '—' : sample.local_ms < 1000 ? sample.local_ms + 'ms' : fmt(Math.round(sample.local_ms / 1000))}</td>
              <td>{sample.ci ? fmt(sample.ci.queue_seconds) : '—'}</td>
              <td>{#if sample.ci}<a href={`${GITHUB}/actions/runs/${sample.ci.run}`} aria-label={`PR #${sample.ci.pr} · run ${sample.ci.run} · ${fmt(sample.ci.run_seconds)}`}>{fmt(sample.ci.run_seconds)}</a>{:else}—{/if}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      <p class="muted">Newest installs first, in UTC. Local shows the last successful verification of the same Git tree. Queue and CI run show time waiting and running. A dash means no record.</p>
    {/if}
    </section>
    {#if timings}
      <section aria-label="Browser timings">
        <h3>This browser · estimated display delay</h3>
        {#each ['board', 'comment'] as metric}
          {@const rows = metric === 'board' ? timings.samples.board : timings.samples.comment}
          <p class="totals"><strong>{metric === 'board' ? 'First view' : 'Comment edit'}</strong> · {rows.length} {rows.length === 1 ? 'sample' : 'samples'}
            {#if !rows.length} · No record{:else if rows.length < 5} · Small sample{/if}
            {#if rows.length}<br />{rows.slice(-4).map(row => row[1]).join(' → ')} ms{/if}
          </p>
        {/each}
        {#if timings.unsupported}<p>Frame timing unsupported</p>{/if}
        {#if timings.skipped}<p>{timings.skipped}</p>{/if}
        {#if timings.memoryOnly}<Notice id="links-storage-unavailable">Storage unavailable · this page only</Notice>{/if}
        <p class="muted">Latest four, oldest first. Up to 20 per measure over 7 days, local to this account.</p>
        <p class="muted">First view starts at navigation and can end on the compact home before the full board loads. It excludes sign-in and Back or Forward visits. Comment edits start at native input or a virtual keyboard preview or edit. Nearby edits count once. Both estimates end at the second animation frame after the change and skip hidden intervals. Actual paint may differ.</p>
      </section>
    {/if}
    <p class="muted">State build is flagged when alternating the previous and current executables on the same host shows the current one above 1.5× and the previous install took at least 100 ms. Install timings and that comparison come from <code>evidence/perf-series.jsonl</code>. Worker statistics come from the journal. Code growth, host timers and the pull request list use the {SNAPSHOT.date} snapshot from <code>company-stats.json</code>.</p>
    {#if clocked.missed}<Notice id="links-stats-stale">{stats ? 'Statistics could not be read again · showing the last ones' : 'Worker and wait statistics could not be read. Trying again.'}</Notice>
    {:else if !stats}<p class="muted" data-stats-wait>Loading worker and wait statistics…</p>{/if}
    <h3>Workers per task</h3>
    {#if stats}
      <p class="totals">{stats.totals.tasks} tasks · {stats.totals.sorties} workers · {stats.totals.delivered} reported · {stats.totals.waiting} waiting · {stats.totals.uncertain} uncertain · {stats.totals.without_report} without report · {stats.totals.wasted} wasted · partial completion unknown · {stats.totals.wait_gaps} waits with a next worker</p>
      {#each stats.tasks as task (task.task)}
        <details class="task">
          <summary>{#if taskHref(task.task)}<a href={taskHref(task.task)}>{task.title}</a>{:else}{task.title}{/if}<span class="muted">{task.sorties.length} workers · {task.delivered} reported · {task.waiting} waiting · {task.without_report} without report · {task.wasted} wasted</span></summary>
          {#each task.sorties as sortie (sortie.sortie)}
            <p class="item"><span><strong>{sortie.owner}</strong> · {sortie.sortie}</span><span>{sortie.claimed_at} → {sortie.reported_at ?? 'no record'} · {sortie.ended_by ? `ended by ${sortie.ended_by}` : 'no end record'} · {fmt(sortie.seconds)}</span></p>
          {/each}
        </details>
      {/each}
    {/if}
    <h3>Waits, last 7 days</h3>
    {#if stats}
      {#if week}
        <p class="totals">{week.resumed.count} resumed · {fmt(week.resumed.seconds)} · {week.open.count} still open{week.open.count ? ` · at least ${fmt(week.open.seconds)}` : ''} · {week.ended.count} ended without a worker · {fmt(week.ended.seconds)}</p>
        <p class="totals">On the commander {fmt(week.held.commander)} · on main {fmt(week.held.main)} · released, awaiting the next start {fmt(week.held.released)} · no record says who {fmt(week.held.unattributed)}</p>
        <p class="muted">From {week.from.slice(0, 16).replace('T', ' ')} to {week.to.slice(0, 16).replace('T', ' ')} UTC, counting only time inside the window. Waits on different tasks overlap, so the totals can exceed seven days. A wait runs from entering waiting until a worker starts, the same worker reports, or the task is accepted or cancelled; an open wait counts up to the end time above, which this page reads again each minute while it is open. An open question names who holds the time when its respondent is the commander or the session holding main. After an answer, or once the task is made ready, the next start belongs to main or automatic resume. Nothing else is attributed, and report wording is never read.</p>
        {#if week.waits.length}
          <details class="task">
            <summary>{week.waits.length} wait{week.waits.length === 1 ? '' : 's'}, longest first, times in UTC</summary>
            {#each week.waits as wait (wait.task + wait.report)}
              {@const href = taskHref(wait.task)}
              <p class="item"><span>{#if href}<a href={href}>{wait.task}</a>{:else}{wait.task}{/if} · {wait.report}</span><span>{wait.waited_at.slice(5, 16).replace('T', ' ')} → {wait.ended_at ? wait.ended_at.slice(5, 16).replace('T', ' ') : week.to.slice(5, 16).replace('T', ' ')} · {ends[wait.end] ?? wait.end} · {fmt(wait.seconds)}{holders(wait.held) ? ` · ${holders(wait.held)}` : ''}</span></p>
            {/each}
          </details>
        {/if}
      {:else}
        <Notice id="links-storage-unavailable" class="muted">The observation time could not be read, so no weekly wait is shown.</Notice>
      {/if}
    {/if}
    <h3>Tokens</h3>
    <p class="muted">The journal has no token record per worker session.</p>
    <h3>Code growth</h3>
    <p class="muted">Weekly handwritten additions from git, {SNAPSHOT.date} snapshot.</p>
    {#each SNAPSHOT.growth.weeks as week (week.week)}
      <p class="item"><span>Week of {week.week}</span><span>+{week.added_handwritten} −{week.deleted_handwritten} handwritten lines · +{week.added_generated} generated</span></p>
    {/each}
    <p class="muted">Growth-gate totals on {SNAPSHOT.date} (<code>ac docs check --profile files --lengths docs</code>):</p>
    {#each SNAPSHOT.growth.totals_lines as line (line)}<p class="item"><span>{line.split(':')[0]}</span><span>{line.split(':')[1]?.trim()}</span></p>{/each}
    <p class="muted">{SNAPSHOT.growth.note}</p>
    <h3>Daily retrospective</h3>
    {#if retroHref}<p class="item"><a href={retroHref}>Daily retrospective task</a><span>Review the last 24 hours.</span></p>
    {:else}<p class="muted">No retrospective task is available.</p>{/if}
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
      <p class="item"><span>{timer.name}</span><span>{timer.description ?? ''}{#if timer.schedule} · <code data-schedule>{timer.schedule}</code>{/if}</span></p>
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
        <summary><a href={`${GITHUB}/pull/${pr.pr}`}>PR #{pr.pr}</a> {pr.title}<span class="muted">{pr.state} · {pr.branch} · {pr.runs.length} runs · reverts 0 · {pr.refresh_commits.length} refresh commits</span></summary>
        {#each pr.runs as run (run.id)}
          <p class="item"><span><a href={`${GITHUB}/actions/runs/${run.id}`}>run {run.id}</a></span><span>{run.conclusion} · queue {fmt(run.queue_seconds)} · run {fmt(run.run_seconds)}</span></p>
        {/each}
        {#each pr.refresh_commits as commit (commit.commit)}
          <p class="item"><span><a href={`${GITHUB}/commit/${commit.commit}`}>refresh {commit.commit.slice(0, 7)}</a></span><span>{commit.at}</span></p>
        {/each}
      </details>
    {/each}
    </section>
  </details>
</section>
<style>
  .links { padding-bottom: var(--g9); }
  h1 { font-size: var(--fs-title); margin: var(--g1) 0; scroll-margin-top: var(--g1); }
  h2 { font-size: var(--fs-ui); color: var(--fg-muted); margin: 0; }
  nav { margin-bottom: var(--g8); }
  .document { display: grid; grid-template-columns: fit-content(50%) minmax(0, 1fr); gap: 0 var(--g5); align-content: center; align-items: baseline; min-height: var(--tap); margin: 0; padding: var(--g1) 0; text-decoration: none; overflow-wrap: anywhere; }
  .document span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font: var(--fs-body)/1.4 var(--sans); color: var(--fg-muted); }
  .document u { text-underline-offset: .18em; }
  nav a:hover, nav summary:hover { background: var(--row); }
  nav > details { padding-left: var(--g5); }
  nav > details > summary { margin-left: calc(-1 * var(--g5)); }
  .children { margin-left: var(--g1); border-left: 1px solid var(--line-strong); padding-left: var(--g5); }
  nav > details, .group { border-bottom: 1px solid var(--line); }
  nav summary, .group > summary { font-weight: 600; line-height: var(--tap); cursor: pointer; overflow-wrap: anywhere; }
  h3 { margin: var(--g6) 0 0; font-size: var(--fs-ui); letter-spacing: .03em; }
  table { width: 100%; table-layout: fixed; border-collapse: collapse; font-size: var(--fs-ui); font-variant-numeric: tabular-nums; }
  th, td { text-align: right; overflow-wrap: anywhere; padding: var(--g1) 0; border-bottom: 1px solid var(--line); }
  th:first-child { text-align: left; }
  time { display: block; font-weight: normal; color: var(--fg-muted); }
  td a { display: inline-flex; align-items: center; justify-content: end; width: 100%; min-height: var(--tap); }
  .regression { color: var(--need); }
  .totals { overflow-wrap: anywhere; margin: var(--g1) 0; font-size: var(--fs-ui); }
  .task summary { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--g0); padding: var(--g1) 0; cursor: pointer; overflow-wrap: anywhere; }
  .task summary span { color: var(--dim); font-size: var(--fs-ui); }
  .item { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: var(--g0) var(--g6); margin: 0; padding: var(--g1) 0; overflow-wrap: anywhere; }
  .item span { color: var(--dim); font-size: var(--fs-ui); }
  .plain { font-weight: 700; color: var(--fg) !important; font-size: inherit !important; }
  @media (max-width: 650px) {
    .item, .document { grid-template-columns: minmax(0, 1fr); }
    .document span { display: none; }
  }
</style>
