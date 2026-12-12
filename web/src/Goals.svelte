<script lang="ts">
  import Squares from './Squares.svelte';
  import { addressOf, latestReport, stamp, repositoryAddress, type Workspace } from './workspace.ts';
  let { data, root, zoom, enter, repo = '' }: { data: Workspace; root: string; zoom: (key: string) => void; enter: (slug: string) => void; repo?: string } = $props();
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const open = $derived(data.goals.filter(g => !g.closed && (!repo || g.repository === repo)));
</script>

{#if open.length}
  <section class="goals" aria-label="Goals">
    <p class="head"><strong>Goals</strong><span class="count">{open.length}</span>
      <button class="jump" onclick={e => e.currentTarget.closest('main')?.querySelector('.waiting')?.scrollIntoView()}>Waiting ↓</button>
    </p>
    {#each open as goal (goal.mission)}
      <div class="goal" data-goal={goal.mission}>
        <p class="goal-head">
          <a href={addressOf(data, root, `mission:${goal.mission}`)} onclick={e => inside(e, () => zoom(`mission:${goal.mission}`))}>{goal.title}</a>
          <Squares squares={goal.work.flatMap(w => w.conditions.map(c => c.square))} />
          {#if goal.repository}<span class="repo"><a href={repositoryAddress(root, goal.repository)} onclick={e => inside(e, () => enter(goal.repository!))}>{goal.repository}</a></span>{/if}
        </p>
        {#each goal.work as work (work.task)}
          {#if work.standing !== 'Complete'}
            {@const since = work.phase === 'waiting' || work.phase === 'reported' ? latestReport(data, work.task)?.recorded_at : null}
            <p class="standing" data-task={work.task}>
              <span class="words">{work.standing}{#if since}{' since '}<time datetime={since}>{stamp(since)}</time>{/if}</span>{#if work.title !== goal.title}{` · ${work.title}`}{/if}
            </p>
          {/if}
        {/each}
      </div>
    {/each}
  </section>
{/if}

<style>
  .goals { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 340px), 1fr)); column-gap: var(--g5); padding: 10px 0; border-bottom: 1px solid var(--line); font-size: var(--fs-body); }
  .head { grid-column: 1 / -1; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g5); margin: 0 0 6px; }
  strong { font-size: var(--fs-read); letter-spacing: .03em; }
  .jump { display: none; margin-left: auto; font-size: var(--fs-ui); background: none; text-decoration: underline; min-height: var(--tap); }
  :global(.stage:has(.waiting)) .jump { display: block; }
  .count { color: var(--dim); }
  .goal { min-width: 0; padding: 6px 0; border-top: 1px solid var(--line); }
  .goal-head { margin: 0; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g4); font-weight: 700; }
  .goal-head :global(.squares) { max-width: 100%; }
  .goal-head a { color: inherit; text-decoration: underline; text-underline-offset: .15em; overflow-wrap: anywhere; }
  .repo { font-size: var(--fs-ui); color: var(--dim); font-weight: 400; }
  .standing { margin: 2px 0 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .words { color: var(--dim); }
</style>
