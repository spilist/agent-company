<script lang="ts">
  import Squares from './Squares.svelte';
  import ConditionList from './ConditionList.svelte';
  import GoalPulse from './GoalPulse.svelte';
  import { addressOf, isSettled, repositoryAddress, type Square, type Workspace } from './workspace.ts';
  import { goalOutcomeLabel } from './outcome.ts';
  let { data, root, zoom, enter, open, repo = '' }: { data: Workspace; root: string; zoom: (key: string) => void; enter: (slug: string) => void; open: (thread: string) => void; repo?: string } = $props();
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const mine = $derived(data.goals.filter(g => !repo || g.repository === repo));
  const registered = $derived(new Set(data.repositories.map(r => r.slug)));
  const live = $derived(mine.filter(g => !g.closed));
  // A closed goal with undecided work is not settled: it keeps its card, its question and its link,
  // and is named apart from the open goals counted here.
  const pending = $derived(mine.filter(g => g.closed && !isSettled(g)));
  const cards = $derived(mine.filter(g => !isSettled(g) || !registered.has(g.repository)));
  // Areas as the server places goals (Lean `areaOf` behind boards.list), in board order; goals in none come last.
  const groups = $derived.by(() => {
    const areas = data.boards.list.filter(b => b.kind === 'area');
    const placed = areas.map(board => ({ key: board.key, board, goals: cards.filter(g => board.goals.includes(g.mission)) })).filter(a => a.goals.length);
    const rest = cards.filter(g => !areas.some(b => b.goals.includes(g.mission)));
    const readable = new Set(data.repositories.filter(r => r.areas.length > 0).map(r => r.slug));
    return [...placed,
      { key: 'none', board: null, goals: rest.filter(g => readable.has(g.repository)) },
      { key: 'unknown', board: null, goals: rest.filter(g => !readable.has(g.repository)) },
    ].filter(a => a.goals.length);
  });
  // The installed build is stated once, apart from acceptance, only beside goals of the home repository it builds.
  const built = $derived(cards.some(g => g.repository === 'ac') ? data.installed : null);
  const summary = (mission: string) => data.home?.goals.find(g => g.mission === mission);
  let chosen = $state<Record<string, boolean>>({});
  // Folded squares keep two rows; red ones come first there so a question is never cut off.
  const drawn = (squares: Square[], whole: boolean) => whole ? squares : [...squares.filter(q => q === 'undecided'), ...squares.filter(q => q !== 'undecided')];
  const shown = (key: string, fallback: boolean) => chosen[key] ?? fallback;
  const flip = (key: string, fallback: boolean) => { chosen[key] = !shown(key, fallback); };
</script>

{#if cards.length}
  <section class="goals board-section" aria-label="Goals" data-destination="goals">
    <p class="head section-title"><strong>Goals</strong><span class="count">{live.length}{#if pending.length}{` open · ${pending.length} closed with open questions`}{/if}</span>
      <button class="jump" onclick={e => e.currentTarget.closest('main')?.querySelector('.waiting')?.scrollIntoView()}>Waiting ↓</button>
    </p>
    {#if built}<details class="build-details" data-build-details><summary>Installed build</summary><p class="installed" data-installed>Accepted does not mean installed. ac's installed build: {built.rev.slice(0, 8)}{built.confirmed ? ' (confirmed by its measured start)' : ' (start not confirmed)'}</p></details>{/if}
    {#each groups as group (group.key)}
      <h3 class="area" data-area-key={group.key}>{#if group.board}<a href={addressOf(data, root, group.board.key)} onclick={e => inside(e, () => zoom(group.board!.key))}>{group.board.title}</a>{:else}{group.key === 'unknown' ? 'Areas unknown' : 'No area'}{/if}</h3>
      {#each group.goals as goal (goal.mission)}
        {@const squares = goal.work.flatMap(w => w.conditions.map(c => c.square))}
        {@const detail = `conditions:${goal.mission}`}
        <div class="goal board-card" data-goal={goal.mission}>
          <p class="goal-head">
            <a href={addressOf(data, root, `mission:${goal.mission}`)} onclick={e => inside(e, () => zoom(`mission:${goal.mission}`))}>{goal.title}</a>
            {#if goal.closed}<span class="repo closed" data-closed>{goalOutcomeLabel(goal.outcome)}{#if isSettled(goal)}{` · ${goal.met} accepted`}{/if}</span>{:else if goal.awaiting_outcome}<span class="repo" data-awaiting-outcome>Awaiting goal outcome</span>{/if}
            {#if goal.dropped}<span class="repo">{goal.dropped} cancelled</span>{/if}
            {#if !registered.has(goal.repository)}<span class="repo">Unknown product {goal.repository}</span>{:else}<span class="repo"><a href={repositoryAddress(root, goal.repository)} onclick={e => inside(e, () => enter(goal.repository!))}>{goal.repository}</a></span>{/if}
          </p>
          <div class="squares-row" class:whole={shown(detail, false)}><Squares squares={drawn(squares, shown(detail, false))} /><button class="fold" data-conditions aria-label={`Conditions of ${goal.title}`} aria-expanded={shown(detail, false)} onclick={() => flip(detail, false)}>Conditions<span class="mark" aria-hidden="true">{shown(detail, false) ? '▾' : '▸'}</span></button></div>
          {#if shown(detail, false)}<ConditionList wrap conditions={goal.work.flatMap(w => w.conditions)} />{/if}
          {#if !goal.work.length}<p>No work assigned</p>{:else if !goal.closed && !goal.pulse?.turns.length}<p>No next step recorded</p>{/if}
          {#if goal.pulse}<GoalPulse pulse={goal.pulse} summary={summary(goal.mission)} mission={goal.mission} repository={goal.repository} {data} {root} {open} {zoom} />{/if}
        </div>
      {/each}
    {/each}
  </section>
{/if}

<style>
  .jump { display: none; margin-left: auto; font-size: var(--fs-ui); background: none; text-decoration: underline; min-height: var(--tap); }
  :global(.stage:has(.waiting)) .jump { display: block; }
  .count { color: var(--dim); }
  .area { margin: var(--g1) 0 0; font-size: var(--fs-ui); font-weight: 400; color: var(--dim); }
  .area a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
  .goal { padding-block: var(--g1) 0; }
  .goal-head { margin: 0; font-weight: 700; }
  .goal-head a { color: inherit; text-decoration: underline; text-underline-offset: .15em; overflow-wrap: anywhere; }
  .repo { margin-left: var(--g2); font-size: var(--fs-ui); color: var(--dim); font-weight: 400; }
  .closed { white-space: nowrap; }
  .fold { min-height: var(--tap); padding: 0; background: none; font-size: var(--fs-ui); color: var(--fg); text-align: left; }
  .mark { margin-left: var(--g1); color: var(--dim); }
  .squares-row { display: flex; align-items: center; gap: var(--g4); }
  .squares-row :global(.squares) { flex: 1; min-width: 0; }
  .squares-row .fold { flex: none; }
  /* Two rows of squares stay visible with no tap, red ones first; opening Conditions shows all of them in order. */
  .squares-row:not(.whole) :global(.squares) { max-height: calc(2em + var(--g0)); overflow: hidden; }
  .squares-row + :global(.conditions) { margin-top: var(--g4); }
  .installed { margin: var(--g1) 0 0; font-size: var(--fs-ui); color: var(--dim); overflow-wrap: anywhere; }
  .build-details { margin: var(--g2) 0; color: var(--dim); font-size: var(--fs-ui); }
  .build-details summary { cursor: pointer; min-height: var(--tap); display: flex; align-items: center; }
</style>
