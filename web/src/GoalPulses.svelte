<script lang="ts">
  import { onMount } from 'svelte';
  import GoalPulse from './GoalPulse.svelte';
  import Notice from './Notice.svelte';
  import { actorName, threadTitle, addressOf, elapsed, placeOf, type HomeGoal, type Listing, type Pulse, type Thread } from './workspace.ts';
  // The goals of a phone's first read: each goal still on the goal overview carries its pulse, the same
  // rows the goal cards of the full board draw, so progress and stalls read before anything else loads.
  let { data, root, open, zoom, recent }: { data: Listing; root: string; open: (thread: string) => void; zoom: (key: string) => void; recent: () => void } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const home = $derived(data.home);
  const cards = $derived(data.goals.filter(g => g.pulse));
  const built = $derived(cards.some(g => g.repository === 'ac') ? data.installed : null);
  const install = $derived(cards.some(g => g.repository === 'ac') ? (home?.installed ?? built) : null);
  const threadOf = (id: string | null) => id ? data.threads.find(t => t.id === id) : undefined;
  const threadLink = (thread: Thread) => ({ href: addressOf(data, root, placeOf(data, thread), thread.id), run: () => open(thread.id) });
  const pulseOf = (row: HomeGoal): Pulse => cards.find(g => g.mission === row.mission)?.pulse ?? { met: row.met, total: row.total, last: row.last, latest_known: row.latest_known, turns: [], more: row.more };
  const sessionName = (session: string) => { const label = actorName(data, session); if (label !== session) return label; const engine = (data.sessions.find(s => s.id === session) as { engine?: string; } | undefined)?.engine; return engine ? `${engine[0].toUpperCase()}${engine.slice(1)} worker` : session; };
  const whoText = (row: NonNullable<Listing['home']>['blocked'][number]) => row.state === 'on_hold' && !row.who ? '' : row.who ? `${row.main ? 'main' : row.former ? `${sessionName(row.who)} (former main)` : sessionName(row.who)}` : '';
  const stateLabel = (value: string) => value === 'on_hold' ? 'On hold' : value === 'queued' ? 'Queued' : value === 'verify_failed' || value === 'queue_blocked' ? 'Blocked' : 'Waiting';
  const when = (at: string | null) => at ? elapsed(at, clock) : '';
  const promiseLink = (thread: string) => { const found = threadOf(thread); return found ? threadLink(found) : null; };
</script>

{#if home}
  {#if home.flow}
    {@const flow = home.flow}
    <section class="flow board-section" aria-label="Work flow">
      <p class="head section-title"><strong>Work flow</strong></p>
      <div class="board-card">
        <strong>{flow.summary}</strong>
        <p>{flow.queue}</p>
        {#each flow.alerts.slice(0, 2) as alert}<Notice id="workspace-work-flow" class="alert">{alert}</Notice>{/each}
        <p>{flow.seat}</p>
        {#each flow.machines as machine}<p>{machine}</p>{/each}
        {#snippet request(id: string)}
          {@const thread = threadOf(id)}
          {#if thread}
            {@const link = threadLink(thread)}
            <p>Check for new work · <a href={link.href} onclick={e => inside(e, link.run)}>{threadTitle(data, thread)} ↗</a></p>
          {/if}
        {/snippet}
        {#each flow.requests.slice(0, 1) as id}{@render request(id)}{/each}
        {#if flow.requests.length > 1 || flow.alerts.length > 2 || flow.requests_more > 0}
          <details><summary>More alerts and conversations{#if flow.requests_more > 0} · {flow.requests_more} more conversations{/if}</summary>
            {#each flow.alerts.slice(2) as alert}<Notice id="workspace-work-flow" class="alert">{alert}</Notice>{/each}
            {#each flow.requests.slice(1) as id}{@render request(id)}{/each}
            {#if flow.requests_more > 0}
              <p><a href={`${root}?recent`} onclick={e => inside(e, recent)}>All conversations · {flow.requests_more} more ↗</a></p>
            {/if}
          </details>
        {/if}
        {#if flow.tasks.length}
          <details><summary>Task owners and reasons</summary>
            {#each flow.tasks as task}<p>{task}</p>{/each}
          </details>
        {/if}
      </div>
    </section>
  {/if}
  {#if home.stalled.main_missing || home.stalled.main_receiver || home.stalled.wip_full || home.stalled.conditions_attention || home.stalled.conditions_unknown}
    <section class="home-stalled board-section" aria-label="Company status">
      {#if home.stalled.main_missing}<Notice id="workspace-main-wait" class="stall need" data-stall="main">No company lead is connected. Your message stays on the board until an owner connects.</Notice>{/if}
      {#if home.stalled.main_receiver}{@const receiver = home.stalled.main_receiver}<Notice id="workspace-main-receiver" class="stall need" data-stall="main-receiver"><strong>Main cannot receive messages:</strong> {receiver.label}{#if receiver.detail}{` · ${receiver.detail}`}{/if}. {receiver.pending} {receiver.pending === 1 ? 'message waits' : 'messages wait'}. {receiver.action}.</Notice>{/if}
      {#if home.stalled.wip_full}<Notice id="workspace-wip-limit" class="stall need" data-stall="wip">Goal limit reached ({home.stalled.wip_open} of {home.stalled.wip_limit}). Close a goal or raise the limit in Settings.</Notice>{/if}
      {#if home.stalled.conditions_attention || home.stalled.conditions_unknown}
        <Notice id="workspace-condition-checks" class="stall" data-stall="conditions">{#if home.stalled.conditions_board}{@const link = { href: addressOf(data, root, home.stalled.conditions_board), run: () => zoom(home.stalled.conditions_board!) }}<a href={link.href} onclick={e => inside(e, link.run)}>{home.stalled.conditions_attention ? `${home.stalled.conditions_attention} checks need attention` : ''}{home.stalled.conditions_attention && home.stalled.conditions_unknown ? ' · ' : ''}{home.stalled.conditions_unknown ? `${home.stalled.conditions_unknown} checks unknown` : ''} ↗</a>{:else}{home.stalled.conditions_attention ? `${home.stalled.conditions_attention} checks need attention` : ''}{home.stalled.conditions_attention && home.stalled.conditions_unknown ? ' · ' : ''}{home.stalled.conditions_unknown ? `${home.stalled.conditions_unknown} checks unknown` : ''}{/if}</Notice>
      {/if}
    </section>
  {/if}
  <section class="promises-brief board-section" aria-label="Promises">
    {#if home.promises.length}
      <p class="head section-title"><strong>Promises</strong><span class="count">{home.promises.length} open{home.promises.some(p => p.overdue) ? ` · ${home.promises.filter(p => p.overdue).length} overdue` : ''}</span></p>
      {#each home.promises as promise (promise.id)}
        {@const target = promiseLink(promise.thread)}
        <p class="promise-row" class:overdue={promise.overdue} data-promise={promise.id} data-overdue={promise.overdue}>
          <strong>{promise.overdue ? 'Overdue' : 'Due'} <time datetime={promise.deadline}>{new Date(promise.deadline).toLocaleString(undefined, { month: 'short', day: 'numeric' })}</time></strong> · {#if target}<a href={target.href} onclick={e => inside(e, target.run)}>{promise.body} ↗</a>{:else}{promise.body}{/if}
        </p>
      {/each}
    {:else if false}
      <p></p>
    {/if}
  </section>
  {#if home.recent}
    {@const recent = home.recent}
    <p class="recent board-section" data-recent-change>{#if recent.thread && threadOf(recent.thread)}{@const link = threadLink(threadOf(recent.thread)!)}<span>Recently changed: </span><a href={link.href} onclick={e => inside(e, link.run)}>{recent.title}{#if recent.at} · {when(recent.at)} ago{/if} ↗</a>{:else if recent.mission}{@const link = { href: addressOf(data, root, `mission:${recent.mission}`), run: () => zoom(`mission:${recent.mission}`) }}<span>Recently changed: </span><a href={link.href} onclick={e => inside(e, link.run)}>{recent.title}{#if recent.at} · {when(recent.at)} ago{/if} ↗</a>{:else}<span>Recently changed: {recent.title}{#if recent.at} · {when(recent.at)} ago{/if}</span>{/if}</p>
  {:else}
    <p class="recent board-section" data-recent-change>Recently changed: No accepted result yet.</p>
  {/if}
  {#if home.blocked.length}
    <section class="blocked-brief board-section" aria-label="Blocked and waiting">
      <p class="head section-title"><strong>Blocked and waiting</strong><span class="count">{home.blocked.length}</span></p>
      {#each home.blocked as row (row.task)}
        {@const thread = threadOf(row.thread)}
        {@const target = thread ? threadLink(thread) : { href: addressOf(data, root, `mission:${row.mission}`), run: () => zoom(`mission:${row.mission}`) }}
        <p class="blocked-row" data-blocked={row.task} data-state={row.state}>
          <b>{stateLabel(row.state)}</b> · <a href={target.href} onclick={e => inside(e, target.run)}>{row.title} ↗</a>{#if whoText(row)}{` · ${whoText(row)}`}{/if}{#if row.since}{` · ${when(row.since)}`}{/if}{#if row.reason}{` · ${row.reason}`}{/if}
        </p>
      {/each}
    </section>
  {/if}
  {#if home.goals.length}
    <section class="goals board-section" aria-label="Goals" data-destination="goals">
      <p class="head section-title"><strong>Goals</strong><span class="count">{home.goals.filter(g => !g.closed).length}{#if home.goals.some(g => g.closed)}{` open · ${home.goals.filter(g => g.closed).length} closed awaiting a decision`}{/if}</span></p>
      {#each home.goals as goal (goal.mission)}
        <div class="goal board-card" data-goal={goal.mission}>
          <p class="goal-head"><a href={addressOf(data, root, `mission:${goal.mission}`)} onclick={e => inside(e, () => zoom(`mission:${goal.mission}`))}>{goal.title}</a>{#if goal.closed}<span class="repo">Closed · awaiting a decision</span>{/if}</p>
          <GoalPulse pulse={pulseOf(goal)} summary={goal} mission={goal.mission} repository={goal.repository} {data} {root} {open} {zoom} />
        </div>
      {/each}
    </section>
  {/if}
  {#if install}
    <details class="build-details board-section" data-build-details>
      <summary>Installed build</summary>
      <p class="installed" data-installed>Accepted does not mean installed. ac's installed build: {install.rev.slice(0, 8)}{install.confirmed ? ' (confirmed by its measured start)' : ' (start not confirmed)'}</p>
    </details>
  {/if}
{:else if cards.length}
  <section class="goals board-section" aria-label="Goals" data-destination="goals">
    <p class="head section-title"><strong>Goals</strong><span class="count">{cards.filter(g => !g.closed).length}{#if cards.some(g => g.closed)}{` open · ${cards.filter(g => g.closed).length} closed awaiting a decision`}{/if}</span></p>
    {#if built}<p class="installed" data-installed>Accepted does not mean installed. ac's installed build: {built.rev.slice(0, 8)}{built.confirmed ? ' (confirmed by its measured start)' : ' (start not confirmed)'}</p>{/if}
    {#each cards as goal (goal.mission)}
      <div class="goal board-card" data-goal={goal.mission}>
        <p class="goal-head"><a href={addressOf(data, root, `mission:${goal.mission}`)} onclick={e => inside(e, () => zoom(`mission:${goal.mission}`))}>{goal.title}</a>{#if goal.closed}<span class="repo">Closed · awaiting a decision</span>{/if}{#if goal.repository}<span class="repo">{goal.repository}</span>{/if}</p>
        <GoalPulse pulse={goal.pulse!} mission={goal.mission} repository={goal.repository} {data} {root} {open} {zoom} />
      </div>
    {/each}
  </section>
{/if}

<style>
  .flow { font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .flow p { margin-block: var(--g1); }
  .flow :global(.alert) { margin-block: var(--g1); color: var(--need); }
  .flow summary { cursor: pointer; line-height: var(--tap); }

  .count { color: var(--dim); }
  :global(.stall) { margin: var(--g2) 0; padding: var(--g2) var(--g3); border-left: 3px solid var(--line-strong); font-size: var(--fs-ui); overflow-wrap: anywhere; }
  :global(.stall.need) { border-color: var(--need); color: var(--need); background: var(--need-bg); }
  :global(.stall a) { color: inherit; }
  .promise-row { margin: var(--g1) 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .promise-row.overdue, .promise-row.overdue strong { color: var(--need); }
  .recent { margin: var(--g2) 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .blocked-row { margin: var(--g1) 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .blocked-row b { color: var(--dim); font-weight: 600; }
  .goal { padding-block: var(--g1) 0; }
  .goal-head { margin: 0; font-weight: 700; overflow-wrap: anywhere; }
  .goal-head a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
  .repo { margin-left: var(--g2); font-size: var(--fs-ui); color: var(--dim); font-weight: 400; }
  .installed { margin: var(--g1) 0 0; font-size: var(--fs-ui); color: var(--dim); overflow-wrap: anywhere; }
  .build-details { margin: var(--g3) 0; color: var(--dim); font-size: var(--fs-ui); }
  .build-details summary { cursor: pointer; min-height: var(--tap); display: flex; align-items: center; }
</style>
