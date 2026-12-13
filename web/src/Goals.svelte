<script lang="ts">
  import Squares from './Squares.svelte';
  import { addressOf, latestReport, stamp, repositoryAddress, type Workspace } from './workspace.ts';
  let { data, root, zoom, enter, repo = '' }: { data: Workspace; root: string; zoom: (key: string) => void; enter: (slug: string) => void; repo?: string } = $props();
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const open = $derived(data.goals.filter(g => !g.closed && (!repo || g.repository === repo)));
</script>

{#if open.length}
  <section class="goals board-section" aria-label="Goals">
    <p class="head section-title"><strong>Goals</strong><span class="count">{open.length}</span>
      <button class="jump" onclick={e => e.currentTarget.closest('main')?.querySelector('.waiting')?.scrollIntoView()}>Waiting ↓</button>
    </p>
    {#each open as goal (goal.mission)}
      <div class="goal board-card" data-goal={goal.mission}>
        <p class="goal-head">
          <a href={addressOf(data, root, `mission:${goal.mission}`)} onclick={e => inside(e, () => zoom(`mission:${goal.mission}`))}>{goal.title}</a>
          <Squares squares={goal.work.flatMap(w => w.conditions.map(c => c.square))} />
          {#if goal.repository}<span class="repo"><a href={repositoryAddress(root, goal.repository)} onclick={e => inside(e, () => enter(goal.repository!))}>{goal.repository}</a></span>{/if}
        </p>
        {#each goal.work as work (work.task)}
          {#if work.standing !== 'Complete'}
            {@const since = work.phase === 'waiting' || work.phase === 'reported' ? latestReport(data, work.task)?.recorded_at : null}
            <p class="standing" data-task={work.task}>
              <span class="words">{work.standing}{#if since}{' since '}<time datetime={since}>{stamp(since)}</time>{/if}</span>{#if work.title !== goal.title}{` · ${work.title}`}{/if}{#if work.repository !== goal.repository}{` · in\u00a0${work.repository}`}{/if}
            </p>
          {/if}
        {/each}
      </div>
    {/each}
  </section>
{/if}

<style>
  .jump { display: none; margin-left: auto; font-size: var(--fs-ui); background: none; text-decoration: underline; min-height: var(--tap); }
  :global(.stage:has(.waiting)) .jump { display: block; }
  .count { color: var(--dim); }
  .goal-head { margin: 0; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g4); font-weight: 700; }
  .goal-head :global(.squares) { max-width: 100%; }
  .goal-head a { color: inherit; text-decoration: underline; text-underline-offset: .15em; overflow-wrap: anywhere; }
  .repo { font-size: var(--fs-ui); color: var(--dim); font-weight: 400; }
  .standing { margin: var(--g0) 0 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .words { color: var(--dim); }
  .goals:has(> .goal ~ .goal) { column-width: var(--width-goal); column-count: 2; column-gap: var(--g5); }
  .goals:has(> .goal ~ .goal) > .head { column-span: all; margin-bottom: var(--g3); }
  .goals:has(> .goal ~ .goal) > .goal { break-inside: avoid; margin: 0 0 var(--g3); }
  .goals:has(> .goal ~ .goal) > .goal:last-child { margin-bottom: 0; }
</style>
