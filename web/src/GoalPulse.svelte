<script lang="ts">
  import { onMount } from 'svelte';
  import { actorName, addressOf, elapsed, parentTitle, type CheckItem, type GoalCheck, type HomeGoal, type Listing, type Pulse } from './workspace.ts';
  // The goal's visible summary comes from the server's bounded home projection. The full turns stay
  // one open away; raw resume prose never reaches the home.
  let { pulse, summary, mission, repository = '', data, root, open, zoom }: { pulse: Pulse; summary?: HomeGoal; mission: string; repository?: string; data: Listing; root: string; open: (thread: string) => void; zoom: (key: string) => void } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const board = $derived(`mission:${mission}`);
  const engine = (session: string) => { const name = (data.sessions.find(s => s.id === session) as { engine?: string } | undefined)?.engine; return name ? name[0].toUpperCase() + name.slice(1) : ''; };
  // A worker session registered without a name is named by its engine rather than its ID.
  const named = (session: string) => { const label = actorName(data, session); return label === session && engine(session) ? `${engine(session)} worker` : label; };
  const holder = (t: Pulse['turns'][number]) => t.pickup ? 'Any member' : t.who === null ? 'Nobody yet' : t.main ? `main (${engine(t.who) || named(t.who)})` : t.former ? `${named(t.who)} (former main)` : named(t.who);
  type Turn = Pulse['turns'][number];
  const next = (t: Turn) => {
    if (t.next === 'hold') return t.turn === 'judge' ? 'on hold awaiting judgment' : 'no worker named';
    if (t.next === 'queue') return 'in the publication queue';
    if (t.next === 'resume') return t.step ?? 'waiting on a condition';
    return t.next === 'assess' ? 'to assess the report' : t.next === 'work' ? 'working' : 'not taken yet';
  };
  const whoLabel = (t: Turn) => t.next === 'hold' ? (t.turn === 'judge' ? holder(t) : 'On hold') : t.next === 'queue' ? (t.turn === 'judge' ? holder(t) : 'Queue') : holder(t);
  const status = (goal: HomeGoal | null) => goal ? [
    goal.working ? `${goal.working} working` : '',
    goal.ready ? `${goal.ready} ready for pickup` : '',
    goal.reported ? `${goal.reported} awaiting assessment` : '',
    goal.waiting ? `${goal.waiting} waiting` : '',
    goal.held ? `${goal.held} on hold` : '',
    goal.queued ? `${goal.queued} queued` : '',
  ].filter(Boolean).join(' · ') || 'No unfinished work' : '';
  const dated = (t: Turn) => {
    if (!t.since) return 'time not recorded';
    const age = elapsed(t.since, clock);
    if (t.dated_by === 'reopened') return t.next === 'hold' ? `unclaimed for ${age}` : `ready for pickup ${age}`;
    if (t.dated_by === 'sortie') return `taken ${age} ago`;
    return t.next === 'resume' ? `waiting ${age}` : `reported ${age} ago`;
  };
  const go = (thread: string | null) => thread ? { href: addressOf(data, root, board, thread), run: () => open(thread) } : { href: addressOf(data, root, board), run: () => zoom(board) };
  const visible = $derived(summary ?? null);
  const check = $derived(summary && !summary.closed ? summary.check ?? null : null);
  const otherChecks = $derived(check?.items?.filter(item => !pulse.turns.some(turn => turn.task === item.task)) ?? []);
  let showChecks = $state(false);
  const sampled = (c: NonNullable<typeof check>) => c.at ? `sampled ${elapsed(c.at, clock)} ago` : c.state === 'uncertain' ? 'no completed sample' : 'no sample';
  const checkText = (c: NonNullable<typeof check>) => {
    const parts = [
      c.unrouted ? `${c.unrouted} with no main to notify` : '',
      c.stalled ? `${c.stalled} past 3h${c.oldest_since ? ` (oldest ${elapsed(c.oldest_since, clock)})` : ''}` : '',
      c.unconfirmed ? `${c.unconfirmed} not yet checked` : '',
      c.watching ? `${c.watching} within 3h` : '',
      c.paused ? `${c.paused} paused on a recorded wait` : '',
      c.waiting ? `${c.waiting} waiting` : '',
      c.recovered ? `${c.recovered} recovered by accepted assessment` : '',
    ].filter(Boolean).join(' · ');
    const update = c.changed_open === undefined ? '' : c.changed_open ? ` · ${c.changed_open} current task${c.changed_open === 1 ? '' : 's'} not covered` : ' · previously open work closed';
    const lead = c.state === 'changed' ? 'Work changed since check' : c.state === 'uncertain' ? 'Last check failed or unfinished' : c.state === 'unobserved' ? 'Not checked yet' : c.state === 'stale' ? 'Check is late' : c.state === 'clear' ? 'Nothing unfinished' : c.state === 'stalled' ? 'Follow-up needed' : c.state === 'unconfirmed' ? 'Unconfirmed' : c.state === 'watching' ? 'Watching' : c.state === 'paused' ? 'Paused' : c.state === 'waiting' ? 'Waiting' : 'Recovered';
    return { lead, update, parts, sample: sampled(c) };
  };
  const holdText = (h: NonNullable<NonNullable<GoalCheck>['items'][number]['hold']>) => {
    if (h.reason && h.by) return `held by ${named(h.by)}: ${h.reason}`;
    if (h.reason) return `held: ${h.reason}`;
    if (h.by) return `held by ${named(h.by)}`;
    if (h.respondent) return h.answer ? `${named(h.respondent)} answered the hold question` : `waiting for ${named(h.respondent)} to answer the hold question`;
    if (h.question) return `hold question ${h.question}`;
    return '';
  };
</script>

{#snippet checked(item: CheckItem)}
  <span class="check-item" data-check-item={item.task}>{' · '}last check: {item.state}{#if item.hold}{' · '}{holdText(item.hold)}{#if item.hold.thread}{@const evidence = go(item.hold.thread)}{' '}<a href={evidence.href} onclick={e => inside(e, evidence.run)}>evidence ↗</a>{/if}{/if}{#if item.changed}{' · '}<b class="since" data-check-changed>changed since this check</b>{/if}{#if item.next}{' · '}{item.changed ? 'advice then' : 'next'}: {item.next}{/if}{#if item.comment}{@const comment = go(item.comment.thread)}{' · '}<a href={comment.href} onclick={e => inside(e, comment.run)}>last comment activity by {named(item.comment.by)} {elapsed(item.comment.at, clock)} ago ↗</a>{/if}</span>
{/snippet}

<div class="pulse" data-pulse={mission}>
  {#if visible}
    <p class="last" data-last><span class="state">{visible.met} of {visible.total} accepted</span>{#if visible.last}{@const link = go(visible.last.thread)}{' · '}<a href={link.href} onclick={e => inside(e, link.run)}>{visible.latest_known ? 'last accepted' : 'accepted'} {#if visible.last.at}<time datetime={visible.last.at} title={new Date(visible.last.at).toLocaleString()}>{elapsed(visible.last.at, clock)} ago</time>{:else}(time not recorded){/if}{#if visible.last.by}{` by ${named(visible.last.by)}`}{/if} — {visible.last.title} ↗</a>{:else}{' · No accepted result yet'}{/if}</p>
    <p class="status" data-status>{status(visible)}</p>
    {#if check}
      {@const text = checkText(check)}
      <p class="check" data-check={check.state}><b>{text.lead}</b>{text.update} · {#if check.at}<time datetime={check.at} title={new Date(check.at).toLocaleString()}>{text.sample}</time>{:else}{text.sample}{/if}{text.parts ? ` · ${text.parts}` : ''}{#if check.stalled}{#if check.moved}{@const link = go(check.moved.thread)}{' · '}<a href={link.href} onclick={e => inside(e, link.run)}>{check.commented} of {check.stalled} with comment activity, last {elapsed(check.moved.at, clock)} ago by {named(check.moved.by)} ↗</a>{:else}{` · ${check.silent} of ${check.stalled} with no comment`}{/if}{/if}</p>
    {/if}
  {:else}
    <p class="last" data-last><span class="state">{pulse.met} of {pulse.total} accepted</span>{#if pulse.last}{@const link = go(pulse.last.thread)}{' · '}<a href={link.href} onclick={e => inside(e, link.run)}>{pulse.latest_known ? 'last accepted' : 'accepted'} {#if pulse.last.at}<time datetime={pulse.last.at} title={new Date(pulse.last.at).toLocaleString()}>{elapsed(pulse.last.at, clock)} ago</time>{:else}(time not recorded){/if}{#if pulse.last.by}{` by ${named(pulse.last.by)}`}{/if} — {pulse.last.title} ↗</a>{:else}{' · No accepted result yet'}{/if}</p>
  {/if}
  <details class="work-details" data-work-details>
    <summary>Work details{visible ? ` (${visible.open} unfinished` + (visible.more ? `, +${visible.more} more` : '') + ')' : ''}</summary>
    {#each pulse.pending_answers ?? [] as answer (answer.question)}
      {@const link = go(answer.thread)}
      <p class="turn" data-respondent={answer.who}><a href={link.href} onclick={e => inside(e, link.run)}>Waiting for {named(answer.who)} to answer ↗</a></p>
    {/each}
    {#if pulse.turns.length}<p class="status">Oldest first · No priority recorded</p>{/if}
    {#each pulse.turns as turn (turn.task)}
      {@const link = go(turn.thread)}
      {@const item = check?.items?.find(i => i.task === turn.task)}
      <p class="turn" data-turn={turn.task} data-who={turn.who} data-former={turn.former || null}><a href={link.href} onclick={e => inside(e, link.run)}><span class="who">{whoLabel(turn)}</span> · {next(turn)} · {turn.title}{turn.repository !== repository ? ` · in\u00a0${turn.repository}` : ''} · {#if turn.since}<time datetime={turn.since} title={new Date(turn.since).toLocaleString()}>{dated(turn)}</time>{:else}{dated(turn)}{/if} ↗</a>{#if item}{@render checked(item)}{:else if check}<span class="check-item" data-check-item={turn.task}> · not covered by last check</span>{/if}</p>
    {/each}
    {#if otherChecks.length}
      <details bind:open={showChecks} data-other-checks>
        <summary>Other tasks at last check ({otherChecks.length})</summary>
        {#if showChecks}
          {#each otherChecks as item (item.task)}
            {@const link = go(item.task)}
            <p class="turn"><a href={link.href} onclick={e => inside(e, link.run)}>{parentTitle(data, { kind: 'task', id: item.task })} ↗</a>{@render checked(item)}</p>
          {/each}
        {/if}
      </details>
    {/if}
    {#if pulse.more}<p class="turn more"><a href={addressOf(data, root, board)} onclick={e => inside(e, () => zoom(board))}>+{pulse.more} more on the goal board ↗</a></p>{/if}
  </details>
</div>

<style>
  .pulse { margin: var(--g1) 0 var(--g2); font-size: var(--fs-ui); }
  p { margin: var(--g1) 0 0; overflow-wrap: anywhere; }
  .state { font-weight: 600; }
  .last { color: var(--fg); }
  .status { color: var(--dim); }
  .check { color: var(--dim); }
  .check b { color: var(--fg); }
  .check[data-check='changed'] b, .check[data-check='stalled'] b, .check[data-check='stale'] b, .check[data-check='uncertain'] b { color: var(--need); }
  .check-item { color: var(--dim); }
  .check-item .since { color: var(--need); font-weight: 600; }
  .turn { color: var(--dim); }
  .turn[data-former] .who { color: var(--need); }
  a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
  .work-details { margin-top: var(--g1); color: var(--dim); }
  .work-details summary { cursor: pointer; min-height: var(--tap); display: flex; align-items: center; }
  @media (max-width: 650px), (pointer: coarse) { .work-details summary { min-height: var(--tap); } }
</style>
