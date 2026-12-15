<script lang="ts">
  import { onMount } from 'svelte';
  import { actorName, addressOf, elapsed, type Listing, type Pulse } from './workspace.ts';
  // One goal's pulse as the server derives it: how much is accepted of all its uncancelled work, its
  // latest accepted result and, oldest first, whose turn each unfinished task is, what comes next and
  // since which record. The first read of a phone and the goal cards of the full board draw it alike.
  let { pulse, mission, repository = '', data, root, open, zoom }: { pulse: Pulse; mission: string; repository?: string; data: Listing; root: string; open: (thread: string) => void; zoom: (key: string) => void } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const board = $derived(`mission:${mission}`);
  const engine = (session: string) => { const name = (data.sessions.find(s => s.id === session) as { engine?: string } | undefined)?.engine; return name ? name[0].toUpperCase() + name.slice(1) : ''; };
  // A worker session registered without a name is named by its engine rather than its ID.
  const named = (session: string) => { const label = actorName(data, session); return label === session && engine(session) ? `${engine(session)} worker` : label; };
  const holder = (t: Pulse['turns'][number]) => t.who === null ? 'Nobody yet' : t.main ? `main (${engine(t.who) || named(t.who)})` : t.former ? `${named(t.who)} (former main)` : named(t.who);
  type Turn = Pulse['turns'][number];
  const next = (t: Turn) => {
    if (t.next === 'hold' || t.next === 'queue') {
      const action = t.step || 'Check pending';
      return t.turn === 'judge' ? `${action} · judge ${holder(t)}` : action;
    }
    if (t.next === 'resume') return t.why ? `waiting until ${t.why}` : 'waiting, no resume condition recorded';
    return t.next === 'assess' ? 'to assess the report' : t.next === 'work' ? 'working' : 'not taken yet';
  };
  const dated = (t: Turn) => {
    if (!t.since) return 'time not recorded';
    const age = elapsed(t.since, clock);
    if (t.dated_by === 'reopened') return t.next === 'hold' ? `unclaimed for ${age}` : `ready for pickup ${age}`;
    if (t.dated_by === 'sortie') return `taken ${age} ago`;
    return t.next === 'resume' ? `waiting ${age}` : `reported ${age} ago`;
  };
  const go = (thread: string | null) => thread ? { href: addressOf(data, root, board, thread), run: () => open(thread) } : { href: addressOf(data, root, board), run: () => zoom(board) };
</script>

<div class="pulse" data-pulse={mission}>
  <p class="last" data-last><span class="state">{pulse.met} of {pulse.total} accepted</span>{#if pulse.last}{@const link = go(pulse.last.thread)}{' · '}<a href={link.href} onclick={e => inside(e, link.run)}>{pulse.latest_known ? 'last accepted' : 'accepted'} {#if pulse.last.at}<time datetime={pulse.last.at} title={new Date(pulse.last.at).toLocaleString()}>{elapsed(pulse.last.at, clock)} ago</time>{:else}(time not recorded){/if}{#if pulse.last.by}{` by ${named(pulse.last.by)}`}{/if} — {pulse.last.title} ↗</a>{:else}{' · No accepted result yet'}{/if}</p>
  {#each pulse.pending_answers ?? [] as answer (answer.question)}
    {@const link = go(answer.thread)}
    <p class="turn" data-respondent={answer.who}><a href={link.href} onclick={e => inside(e, link.run)}>Waiting for {named(answer.who)} to answer ↗</a></p>
  {/each}
  {#each pulse.turns as turn (turn.task)}
    {@const link = go(turn.thread)}
    <p class="turn" data-turn={turn.task} data-who={turn.who} data-former={turn.former || null}><a href={link.href} onclick={e => inside(e, link.run)}><span class="who">{turn.next === 'hold' ? 'On hold' : turn.next === 'queue' ? 'Queue' : holder(turn)}</span> · {next(turn)} · {turn.title}{turn.repository !== repository ? ` · in\u00a0${turn.repository}` : ''} · {#if turn.since}<time datetime={turn.since} title={new Date(turn.since).toLocaleString()}>{dated(turn)}</time>{:else}{dated(turn)}{/if} ↗</a></p>
  {/each}
  {#if pulse.more}<p class="turn more"><a href={addressOf(data, root, board)} onclick={e => inside(e, () => zoom(board))}>+{pulse.more} more on the goal board ↗</a></p>{/if}
</div>

<style>
  .pulse { margin: var(--g1) 0 var(--g2); font-size: var(--fs-ui); }
  p { margin: var(--g1) 0 0; overflow-wrap: anywhere; }
  .state { font-weight: 600; }
  .last { color: var(--fg); }
  .turn { color: var(--dim); }
  .turn[data-former] .who { color: var(--need); }
  a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
</style>
