<script lang="ts">
  import { actorName, type Goal, type Workspace } from './workspace.ts';
  let { data, focus, open }: { data: Workspace; focus: (mission: string) => void; open: (thread: string) => void } = $props();
  const folded = (goal: Goal) => goal.closed && !goal.work.some(w => w.undecided);
  const closed = $derived(data.goals.filter(folded));
</script>

{#snippet line(goal: Goal)}
  <button class="goal" onclick={() => focus(goal.mission)}><b>{goal.title}</b><span class="tally">{goal.met} of {goal.work.length} met{goal.dropped ? ` · ${goal.dropped} dropped` : ''} ↗</span></button>
{/snippet}

<section class="goals" aria-label="Goals and commitments"><strong>Goals</strong>
  {#if !data.goals.length}<p>Your first goal can start with a message to main.</p>{:else if closed.length === data.goals.length}<p>No goal has unfinished work.</p>{/if}
  {#each data.goals as goal (goal.mission)}{#if !folded(goal)}
    {@render line(goal)}
    {#if !goal.untouched}{#each goal.work as work (work.task)}{#if work.phase !== 'accepted' || work.undecided}
      <button class="work" class:undecided={work.undecided} data-phase={work.phase} onclick={() => open(work.task)}>{work.title}<span>{work.standing} · judge {actorName(data, work.judge)}</span></button>
    {/if}{/each}{/if}
  {/if}{/each}
  {#if closed.length}<details><summary>{closed.length} finished or cancelled</summary>{#each closed as goal (goal.mission)}{@render line(goal)}{/each}</details>{/if}
</section>

<style>
  .goals { padding: 4px 0 10px; border-bottom: 1px solid #eee; font-size: 13px; }
  strong { font-size: 18px; }
  p { margin: 0; color: #666; }
  button { display: flex; flex-wrap: wrap; gap: 0 10px; justify-content: space-between; width: 100%; max-width: 534px; border: 0; background: none; padding: 3px 0; text-align: left; overflow-wrap: anywhere; }
  .goal { margin-top: 4px; color: #1a4fa0; }
  .tally, .work span { color: #666; }
  .tally { white-space: nowrap; }
  .work { padding-left: 14px; }
  .work.undecided span { color: #7a4a00; font-weight: 600; }
  details { margin-top: 4px; color: #666; }
  summary { cursor: pointer; padding: 2px 0; }
</style>
