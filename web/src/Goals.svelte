<script lang="ts">
  import Squares from './Squares.svelte';
  import { actorName, addressOf, repositoryAddress, type Workspace } from './workspace.ts';
  let { data, root, zoom, enter, repo = '' }: { data: Workspace; root: string; zoom: (key: string) => void; enter: (slug: string) => void; repo?: string } = $props();
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const open = $derived(data.goals.filter(g => !g.closed && (!repo || g.repository === repo)));
  const memberOf = (workTask: string) => data.threads.find(t => t.target.kind === 'task' && t.target.id === workTask);
</script>

{#if open.length}
  <section class="goals" aria-label="Goals">
    <p class="head"><strong>Goals</strong><span class="count">{open.length}</span></p>
    {#each open as goal (goal.mission)}
      <div class="goal" data-goal={goal.mission}>
        <p class="goal-head">
          <a href={addressOf(data, root, `mission:${goal.mission}`)} onclick={e => inside(e, () => zoom(`mission:${goal.mission}`))}>{goal.title}</a>
          <Squares squares={goal.work.flatMap(w => w.conditions.map(c => c.square))} />
          {#if goal.repository}<span class="repo">Repository <a href={repositoryAddress(root, goal.repository)} onclick={e => inside(e, () => enter(goal.repository!))}>{goal.repository}</a></span>{/if}
        </p>
        {#each goal.work as work (work.task)}
          {#if work.standing !== 'Complete'}
            <p class="standing" data-task={work.task}>
              <span class="work-title">{work.title}</span>
              <span class="words">{work.standing} · member {memberOf(work.task)?.session ? actorName(data, memberOf(work.task)!.session!) : 'no member assigned'} · judge {actorName(data, work.judge)}</span>
            </p>
          {/if}
        {/each}
      </div>
    {/each}
  </section>
{/if}

<style>
  .goals { padding: 10px 0; border-bottom: 1px solid var(--line); font-size: var(--fs-body); }
  .head { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g5); margin: 0 0 6px; }
  strong { font-size: var(--fs-read); letter-spacing: .03em; }
  .count { color: var(--dim); }
  .goal { max-width: 720px; margin-top: 8px; padding: 10px 12px; border: 1px solid var(--line-strong); border-radius: var(--r-l); background: var(--surface); }
  .goal-head { margin: 0; display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g4); font-weight: 700; }
  .goal-head a { color: inherit; text-decoration: underline; text-underline-offset: .15em; overflow-wrap: anywhere; }
  .repo { font-size: var(--fs-ui); color: var(--dim); font-weight: 400; }
  .standing { margin: 4px 0 0; display: flex; flex-wrap: wrap; gap: 0 var(--g4); font-size: var(--fs-ui); color: var(--dim); }
  .work-title { color: var(--fg); overflow-wrap: anywhere; }
  .words { overflow-wrap: anywhere; }
</style>
