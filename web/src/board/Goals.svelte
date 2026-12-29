<script lang="ts">
  import { onMount } from 'svelte';
  import Cells from './Cells.svelte';
  import { goalOutcomeLabel } from '../journal/outcome.ts';
  import { oneLine } from '../shared/messageText.ts';
  import { cardsOf, homeOf, rowsOf, STATES, tallyOf, week, type Card, type Row, type Tally } from './goals.ts';
  import { actorName, addressOf, repositoryAddress, parentTitle } from '../threads/threads.ts';
  import { elapsed, inside } from '../shared/basics.ts';
  import type { CheckHold, CheckItem, GoalCheck, BoardListing } from './board.ts';
  let { data, root, zoom, enter, open, repo = '' }: { data: BoardListing; root: string; zoom: (key: string) => void; enter: (slug: string) => void; open: (thread: string) => void; repo?: string } = $props();
  let width = $state(0), clock = $state(Date.now()), opened = $state<string[]>([]);
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const cards = $derived(cardsOf(data, repo).map(goal => ({ goal, tally: tallyOf(data, goal), days: week(goal, clock) })));
  const live = $derived(cards.filter(c => !c.goal.closed).length);
  const phone = $derived(width <= 880), few = $derived(phone ? 1 : 2), across = $derived(phone ? Math.max(34, Math.floor(width / 6)) : 34);
  const high = $derived(Math.max(phone ? 1 : 5, ...cards.map(c => Math.ceil((c.tally.accepted + c.tally.left) / across))));
  const peak = $derived(Math.max(1, ...cards.flatMap(c => c.days)));
  const totals = $derived(Object.fromEntries(STATES.map(([state]) => [state, cards.reduce((total, c) => total + c.tally[state], 0)])) as Tally);
  const columns = $derived(totals.stopped || totals.undecided ? STATES : STATES.slice(2));
  const several = $derived(new Set(cards.map(c => c.goal.repository)).size > 1);
  const areaOf = (goal: Card) => data.boards.list.find(b => b.kind === 'area' && b.goals.includes(goal.mission));
  const go = (goal: Card, thread: string | null) => { const key = `mission:${goal.mission}`; return thread ? { href: addressOf(data, root, key, thread), run: () => open(thread) } : { href: addressOf(data, root, key), run: () => zoom(key) }; };
  const flip = (missions: string[]) => { opened = missions.every(m => opened.includes(m)) ? opened.filter(m => !missions.includes(m)) : [...new Set([...opened, ...missions])]; };
  const tasks = (n: number) => `${n} ${n === 1 ? 'task' : 'tasks'}`;
  const count = (n: number | undefined, said: string) => n ? `${tasks(n)} ${said}` : '';
  const checked = (c: GoalCheck, all: boolean, left: number) => [
    c.state === 'uncertain' ? 'The last check failed or did not finish' : c.state === 'stale' ? 'The next check is late' : '',
    count(c.stalled, `had not moved for 3 hours, ${c.silent} of ${c.stalled} without a comment`),
    ...all ? [count(c.unrouted, 'had nobody to tell'), count(c.unconfirmed, 'not looked at'), count(c.paused, 'paused on a recorded wait'), count(c.recovered, 'recovered by an accepted result')] : [],
    c.at ? `Last checked ${elapsed(c.at, clock)} ago` : c.state === 'uncertain' ? '' : 'Not checked yet',
    c.changed_open === 0 ? all ? `${left ? 'some of' : 'all'} the unfinished work it saw has closed since` : '' : count(c.changed_open, 'new or changed since'),
  ].filter(Boolean).join(' · ');
  const alarm = (c?: GoalCheck) => !!c && (['uncertain', 'stale', 'stalled'].includes(c.state) || c.stalled > 0);
  const held = (h: CheckHold) => [h.by ? `held by ${actorName(data, h.by)}` : h.reason ? 'held' : '', h.reason ?? (h.respondent ? `${actorName(data, h.respondent)} ${h.answer ? 'answered' : 'had not answered'} the hold question` : h.question ? `hold question ${h.question}` : '')].filter(Boolean).join(': ');
</script>

{#snippet numbers(tally: Tally)}
  {#each columns as [state, word] (state)}
    <span class="number" class:none={!tally[state]} data-count={state}>{tally[state]}<span class="word">{word.toLowerCase()}</span></span>
  {/each}
{/snippet}
{#snippet sample(goal: Card, item: CheckItem)}
  {@const work = go(goal, item.task)}{@const comment = item.comment}
  <p data-check-item={item.task}><a href={work.href} onclick={e => inside(e, work.run)}>{oneLine(parentTitle(data, { kind: 'task', id: item.task }))}</a>: {item.state}{#if item.hold}{` · ${held(item.hold)}`}{#if item.hold.thread}{@const evidence = go(goal, item.hold.thread)}{' · '}<a href={evidence.href} onclick={e => inside(e, evidence.run)}>evidence</a>{/if}{/if}{#if item.changed}{' · '}<b data-check-changed>changed since this check</b>{/if}{item.next ? ` · ${item.changed ? 'advice then' : 'next'}: ${item.next}` : ''}{#if comment}{@const said = go(goal, comment.thread)}{' · '}<a href={said.href} onclick={e => inside(e, said.run)}>comment by {actorName(data, comment.by)} {elapsed(comment.at, clock)} ago</a>{/if}</p>
{/snippet}
{#snippet line(goal: Card, row: Row, single: boolean)}
  {@const link = go(goal, row.thread)}
  {@const repo = row.repository === goal.repository ? '' : ` in ${row.repository}`}
  {@const repeated = single && row.thread !== null && row.title === oneLine(goal.title)}
  <li data-turn={row.task} data-state={row.state} data-who={row.holder} data-former={row.former || undefined}><span class="state">{row.word}</span>{#if repeated}<a class="task-open" href={link.href} aria-label={`Open task: ${row.title}${repo}`} title={`${row.title}${repo}`} onclick={e => inside(e, link.run)}>Open task{repo} ↗</a>{:else}<a href={link.href} title={row.title} onclick={e => inside(e, link.run)}>{row.title}{row.repository === goal.repository ? '' : ` in\u00a0${row.repository}`}</a>{/if}<span class="why" title={row.reason}>{row.reason}</span><span title={row.who}>{row.who}</span><span class="since">{row.since ? `${row.dated}${elapsed(row.since, clock)}` : ''}</span></li>
{/snippet}

{#if cards.length}
  <section bind:clientWidth={width} class="goals board-section" aria-label="Goals" data-destination="goals" class:more={columns.length > 3}>
    <div class="line top"><p class="section-title"><strong>Goals</strong><span class="dim">{live}{live < cards.length ? ` open, ${cards.length - live} closed` : ''}</span><button class="jump" onclick={e => e.currentTarget.closest('main')?.querySelector('.waiting')?.scrollIntoView()}>Waiting below ↓</button></p>
      <span class="week">Last 7 days</span><span class="chart"><Cells accepted={1} left={0} /> Accepted <Cells accepted={0} left={1} /> Left</span>
      <span class="counts">{#each columns as [state, word] (state)}<span>{word}</span>{/each}</span></div>
    {#each cards as { goal, tally, days } (goal.mission)}
      {@const home = homeOf(data, goal)}{@const last = home?.last ?? goal.pulse?.last}{@const area = areaOf(goal)}{@const whole = opened.includes(goal.mission)}{@const title = go(goal, null)}{@const known = data.repositories.some(r => r.slug === goal.repository)}
      {@const rows = rowsOf(data, goal, repo)}{@const more = tally.left - rows.length}{@const single = rows.length === 1 && tally.left === 1}{@const blind = rows.slice(few).filter(r => r.word === 'Unknown').length}
      <div data-goal={goal.mission}><div class="line">
        <div class="name">
          <a class="title" href={title.href} onclick={e => inside(e, title.run)}>{goal.title}</a>
          <p class="dim">{#if area || several || !known}<span class="place">{#if area}<a href={addressOf(data, root, area.key)} onclick={e => inside(e, () => zoom(area.key))}>{area.title}</a>{/if}{#if !known}{area ? ' · ' : ''}Unknown product {goal.repository}{:else if several}{area ? ' · ' : ''}<a href={repositoryAddress(root, goal.repository)} onclick={e => inside(e, () => enter(goal.repository))}>{goal.repository}</a>{/if}</span>{/if}{#if goal.closed || goal.awaiting_outcome}<span data-outcome>{goal.closed ? `${goalOutcomeLabel(goal.outcome)}${goal.work?.some(w => w.undecided) ?? home ? ', a question is open' : ''}` : 'Awaiting goal outcome'}</span>{/if}<span class="last" data-last>{#if last}{@const link = go(goal, last.thread)}<a href={link.href} onclick={e => inside(e, link.run)}>{#if last.at}{(home ?? goal.pulse)?.latest_known ? 'Last accepted' : 'Accepted'} <time datetime={last.at} title={`${new Date(last.at).toLocaleString()}${last.by ? ` by ${actorName(data, last.by)}` : ''}`}>{elapsed(last.at, clock)} ago</time>{:else}Accepted, time not recorded{/if}: {oneLine(last.title)}</a>{:else}{tally.accepted ? 'Accepted, time not recorded' : ''}{/if}</span></p>
        </div>
        <span class="week">{#if goal.work}<svg role="img" aria-label={`Accepted per day, oldest first: ${days.join(', ')}`} width="55" height="24"><title>{days.join(', ')}</title>{#each days as n, day (day)}<rect x={day * 8} y={n ? 23 - Math.max(2, n / peak * 23) : 23} width="7" height={n ? Math.max(2, n / peak * 23) : 1} class:zero={!n} />{/each}</svg>{/if}</span>
        <span class="chart"><Cells accepted={tally.accepted} left={tally.left} {high} /></span>
        <button class="counts" aria-expanded={whole} aria-label={`Unfinished tasks of ${goal.title}`} onclick={() => flip([goal.mission])}>{@render numbers(tally)}<span class="mark" aria-hidden="true">{whole ? '▾' : '▸'}</span></button>
      </div>
      <div class="tasks">
        <ul class:whole>{#each whole ? rows : rows.slice(0, few) as row (row.task)}{@render line(goal, row, single)}{/each}</ul>
        {#if whole}
          {#each goal.pulse?.pending_answers ?? [] as answer (answer.question)}{@const link = go(goal, answer.thread)}<p data-respondent={answer.who}><a href={link.href} onclick={e => inside(e, link.run)}>Waiting for {actorName(data, answer.who)} to answer</a></p>{/each}
          <p>{#if more > 0}<a href={title.href} onclick={e => inside(e, title.run)}>{more} more on the goal board</a>{goal.dropped ? ' · ' : ''}{/if}{goal.dropped ? `${goal.dropped} cancelled` : ''}</p>
        {:else if blind}<p class="alarm" data-unknown>{tasks(blind)} in an unknown state</p>{/if}
        {#if home?.check && (whole || alarm(home.check) || home.check.changed_open)}{@const check = home.check}
          {#if check.items.length}<details data-check={check.state} class:alarm={alarm(check)}><summary><time datetime={check.at}>{checked(check, whole, tally.left)}</time></summary>{#each check.items as item (item.task)}{@render sample(goal, item)}{/each}</details>
          {:else}<p data-check={check.state} class:alarm={alarm(check)}>{checked(check, whole, tally.left)}</p>{/if}
        {/if}
      </div></div>
    {/each}
    {#if cards.length > 1}{@const all = cards.map(c => c.goal.mission)}
      <div class="line total"><span class="name">All goals</span><button class="counts" aria-expanded={all.every(m => opened.includes(m))} aria-label="Unfinished tasks of all goals" onclick={() => flip(all)}>{@render numbers(totals)}<span class="mark" aria-hidden="true">{all.every(m => opened.includes(m)) ? '▾' : '▸'}</span></button></div>
    {/if}
  </section>
{/if}

<style>
  .line { display: grid; grid-template-columns: minmax(0, 1fr) 64px 204px max-content; gap: 0 var(--g7); align-items: center; padding: var(--g3) 0 var(--g1); border-top: 1px solid var(--line); font-size: var(--fs-ui); }
  .line.top { align-items: baseline; padding-top: 0; border-top: 0; color: var(--dim); }
  .top > span { white-space: nowrap; }
  .total .counts { grid-column: 4; }
  .total { padding: 0; }
  .top strong { color: var(--fg); }
  .name { min-width: 0; }
  .title { font-size: var(--fs-body); font-weight: 700; overflow-wrap: anywhere; }
  p { margin: var(--g1) 0 0; overflow-wrap: anywhere; }
  .name p { display: grid; grid-auto-flow: column; justify-content: start; white-space: nowrap; }
  .name p:has(.place) { grid-template-columns: fit-content(30%); }
  .name p > * + *::before { content: '·'; margin: 0 var(--g2); }
  .name p > .last:empty { display: none; }
  .name .place, .name .last { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  summary { cursor: pointer; }
  .dim, .tasks { color: var(--dim); }
  .counts { display: grid; grid-template-columns: 78px 48px 56px 12px; align-items: baseline; padding: 0; background: none; color: inherit; font-size: var(--fs-ui); text-align: right; }
  .more .counts { grid-template-columns: 52px 74px 78px 48px 56px 12px; }
  button.counts { min-height: var(--tap); align-items: center; font-variant-numeric: tabular-nums; }
  .number { font-size: var(--fs-body); }
  .none, .mark { color: var(--dim); }
  .number .word { display: none; }
  .week svg { display: block; }
  rect { fill: var(--work); }
  rect.zero { fill: var(--line-strong); }
  ul { margin: 0; padding: 0; list-style: none; }
  .tasks { padding: 0 0 var(--g4); font-size: var(--fs-ui); }
  .jump { display: none; padding: 0 var(--g3); background: none; color: inherit; font-size: var(--fs-ui); text-decoration: underline; }
  :global(.stage:has(.waiting)) .jump { display: inline-block; }
  li { display: grid; grid-template-columns: 80px minmax(0, 4fr) minmax(0, 5fr) 64px 104px; gap: 0 var(--g7); padding: var(--g0) var(--g8) var(--g0) 0; }
  li > * { min-width: 0; overflow-wrap: anywhere; }
  ul:not(.whole) > li > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  p.alarm, .alarm summary { color: var(--fg); }
  .since { text-align: right; font-variant-numeric: tabular-nums; }
  @container stage (min-width: 1000px) {
    .line { grid-template-columns: minmax(0, 1fr) 76px 204px max-content; }
    .counts { column-gap: var(--g4); }
  }
  @container stage (min-width: 1500px) {
    .line { grid-template-columns: minmax(0, 1fr) 84px 255px max-content; }
    [data-goal] .week svg, [data-goal] .chart :global(svg) { zoom: 1.25; }
  }
  @container stage (max-width: 880px) {
    .line, .total { grid-template-columns: minmax(0, 1fr); gap: 0; }
    [data-goal] .line { display: flex; flex-wrap: wrap; gap: 0 var(--g5); }
    .line .name { flex: 1 0 100%; }
    .line .counts { flex: 1 1 auto; }
    .name p { margin-bottom: var(--g3); }
    [data-outcome] + .last { grid-area: 2 / 1 / auto / span 3; }
    .name [data-outcome] + .last::before { content: none; }
    .top .chart, .top .week, .top .counts, .week { display: none; }
    .total .counts { grid-column: 1; }
    .counts { display: flex; flex-wrap: wrap; gap: 0 var(--g5); }
    .number .word { display: inline; margin-left: var(--g1); color: var(--dim); font-size: var(--fs-ui); }
    .number.none { display: none; }
    .mark { margin-left: auto; }
    [data-goal] .chart { line-height: 0; }
    button.counts { margin: calc(-1 * var(--g3)) 0; }
    .total button.counts { margin: 0; }
    li { padding-right: 0; grid-template-columns: max-content minmax(0, 1fr) max-content; gap: 0 var(--g3); min-height: var(--ctl-l); align-content: center; }
    li a { grid-area: 1 / 2; }
    li .since { grid-area: 1 / 3; }
    li .why { grid-column: 1 / -1; }
    li .why + span { grid-column: 1 / -1; }
    ul:not(.whole) .why + span, li span:empty { display: none; }
  }
</style>
