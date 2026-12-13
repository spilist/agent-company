<script lang="ts">
  import Squares from './Squares.svelte';
  import ConditionList from './ConditionList.svelte';
  import { tallyOf, type Tally } from './board.generated.ts';
  import { addressOf, latestReport, placeOf, stamp, repositoryAddress, type Goal, type Square, type Workspace } from './workspace.ts';
  let { data, root, zoom, enter, open, repo = '' }: { data: Workspace; root: string; zoom: (key: string) => void; enter: (slug: string) => void; open: (thread: string) => void; repo?: string } = $props();
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const live = $derived(data.goals.filter(g => !g.closed && (!repo || g.repository === repo)));
  // Areas as the server places goals (Lean `areaOf` behind boards.list), in board order; goals in none come last.
  const groups = $derived.by(() => {
    const areas = data.boards.list.filter(b => b.kind === 'area');
    const placed = areas.map(board => ({ key: board.key, board, goals: live.filter(g => board.goals.includes(g.mission)) })).filter(a => a.goals.length);
    const rest = live.filter(g => !areas.some(b => b.goals.includes(g.mission)));
    return rest.length ? [...placed, { key: 'none', board: null, goals: rest }] : placed;
  });
  // Where a task stands comes from the Lean `tally` table, keyed by the phase the state already carries.
  const lists: [Exclude<Tally, 'accepted'>, string][] = [['awaiting', 'awaiting review'], ['remaining', 'remaining'], ['cancelled', 'cancelled']];
  // A goal folds its lists only when more of its tasks are unaccepted than fit beside the other goals.
  const LARGE = 5;
  const rowsOf = (goal: Goal, tally: Tally) => goal.work.filter(w => tallyOf(w.phase) === tally);
  const inWaiting = (task: string) => (data.waiting ?? []).some(w => w.kind === 'work' && w.task === task);
  function unfolded(goal: Goal, tally: Tally) {
    const rows = rowsOf(goal, tally);
    if (data.waiting && rows.every(w => inWaiting(w.task))) return false;
    return goal.work.length - goal.met <= LARGE;
  }
  let chosen = $state<Record<string, boolean>>({});
  const fold = (goal: Goal, tally: Tally) => `${goal.mission}:${tally}`;
  // A folded list still shows its undecided tasks, so a question stays one tap from its conversation
  // without unfolding the rest of a large goal.
  const listed = (goal: Goal, tally: Tally) => shown(fold(goal, tally), unfolded(goal, tally)) ? rowsOf(goal, tally) : rowsOf(goal, tally).filter(w => w.undecided);
  // Folded squares keep three rows; red ones come first there so a question is never cut off.
  const drawn = (squares: Square[], whole: boolean) => whole ? squares : [...squares.filter(q => q === 'undecided'), ...squares.filter(q => q !== 'undecided')];
  const shown = (key: string, fallback: boolean) => chosen[key] ?? fallback;
  const flip = (key: string, fallback: boolean) => { chosen[key] = !shown(key, fallback); };
</script>

{#if live.length}
  <section class="goals board-section" aria-label="Goals">
    <p class="head section-title"><strong>Goals</strong><span class="count">{live.length}</span>
      <button class="jump" onclick={e => e.currentTarget.closest('main')?.querySelector('.waiting')?.scrollIntoView()}>Waiting ↓</button>
    </p>
    {#each groups as group (group.key)}
      <h3 class="area" data-area-key={group.key}>{#if group.board}<a href={addressOf(data, root, group.board.key)} onclick={e => inside(e, () => zoom(group.board!.key))}>{group.board.title}</a>{:else}No area{/if}</h3>
      {#each group.goals as goal (goal.mission)}
        {@const squares = goal.work.flatMap(w => w.conditions.map(c => c.square))}
        {@const detail = `conditions:${goal.mission}`}
        <div class="goal board-card" data-goal={goal.mission}>
          <p class="goal-head">
            <a href={addressOf(data, root, `mission:${goal.mission}`)} onclick={e => inside(e, () => zoom(`mission:${goal.mission}`))}>{goal.title}</a>
            {#if goal.repository}<span class="repo"><a href={repositoryAddress(root, goal.repository)} onclick={e => inside(e, () => enter(goal.repository!))}>{goal.repository}</a></span>{/if}
          </p>
          <div class="squares-row" class:whole={shown(detail, false)}><Squares squares={drawn(squares, shown(detail, false))} /><button class="fold" data-conditions aria-label={`Conditions of ${goal.title}`} aria-expanded={shown(detail, false)} onclick={() => flip(detail, false)}>Conditions<span class="mark" aria-hidden="true">{shown(detail, false) ? '▾' : '▸'}</span></button></div>
          <p class="tally"><span data-tally="accepted">{goal.met} {goal.met === 1 ? 'task' : 'tasks'} accepted</span>
            {#each lists as [tally, word] (tally)}
              {@const count = rowsOf(goal, tally).length}
              {#if count}<button class="fold" data-tally={tally} aria-expanded={shown(fold(goal, tally), unfolded(goal, tally))} onclick={() => flip(fold(goal, tally), unfolded(goal, tally))}>{count} {word}<span class="mark" aria-hidden="true">{shown(fold(goal, tally), unfolded(goal, tally)) ? '▾' : '▸'}</span></button>{/if}
            {/each}
          </p>
          {#if shown(detail, false)}<ConditionList wrap conditions={goal.work.flatMap(w => w.conditions)} />{/if}
          {#each lists as [tally] (tally)}
            {#if listed(goal, tally).length}
              <div class="rows" data-tally={tally}>
                {#each listed(goal, tally) as work (work.task)}
                  {@const since = work.phase === 'waiting' || work.phase === 'reported' ? latestReport(data, work.task)?.recorded_at : null}
                  {@const words = tally === 'remaining' || work.undecided || (!since && work.title === goal.title) ? work.standing : ''}
                  {@const thread = data.threads.find(t => t.target.kind === 'task' && t.target.id === work.task)}
                  {#snippet line()}<span class="words">{words}{#if since}{`${words ? ' since' : 'Since'} `}<time datetime={since}>{stamp(since)}</time>{/if}</span>{#if work.title !== goal.title}{`${words || since ? ' · ' : ''}${work.title}`}{/if}{#if work.repository !== goal.repository}{` · in\u00a0${work.repository}`}{/if}{/snippet}
                  <p class="standing" data-task={work.task}>{#if thread}<a href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}>{@render line()}</a>{:else}{@render line()}{/if}</p>
                {/each}
              </div>
            {/if}
          {/each}
        </div>
      {/each}
    {/each}
  </section>
{/if}

<style>
  .jump { display: none; margin-left: auto; font-size: var(--fs-ui); background: none; text-decoration: underline; min-height: var(--tap); }
  :global(.stage:has(.waiting)) .jump { display: block; }
  .count { color: var(--dim); }
  .area { margin: var(--g4) 0 var(--g1); font-size: var(--fs-ui); font-weight: 400; color: var(--dim); }
  .area a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
  .goal-head { margin: 0; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g4); font-weight: 700; }
  .goal-head a { color: inherit; text-decoration: underline; text-underline-offset: .15em; overflow-wrap: anywhere; }
  .repo { font-size: var(--fs-ui); color: var(--dim); font-weight: 400; }
  .fold { min-height: var(--tap); padding: 0; background: none; font-size: var(--fs-ui); color: var(--fg); text-align: left; }
  .mark { margin-left: var(--g1); color: var(--dim); }
  .squares-row { display: flex; align-items: center; gap: var(--g4); }
  .squares-row :global(.squares) { flex: 1; min-width: 0; }
  .squares-row .fold { flex: none; }
  /* Three rows of squares stay visible with no tap, red ones first; opening Conditions shows all of them in order. */
  .squares-row:not(.whole) :global(.squares) { max-height: calc(3em + 2 * var(--g0)); overflow: hidden; }
  /* The 44px tap height reaches into the card's bottom padding rather than adding a blank band. */
  .tally { margin: 0 0 calc(-1 * var(--g4)); display: flex; flex-wrap: wrap; align-items: center; gap: 0 var(--g5); font-size: var(--fs-ui); }
  .tally + .rows, .tally + :global(.conditions) { margin-top: var(--g4); }
  .rows { margin: 0 0 var(--g2); }
  .standing { margin: var(--g0) 0 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .words { color: var(--dim); }
  .standing a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
</style>
