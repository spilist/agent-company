<script lang="ts">
  import GoalPulse from './GoalPulse.svelte';
  import { addressOf, type Listing } from './workspace.ts';
  // The goals of a phone's first read: each goal still on the goal overview carries its pulse, the same
  // rows the goal cards of the full board draw, so progress and stalls read before anything else loads.
  let { data, root, open, zoom }: { data: Listing; root: string; open: (thread: string) => void; zoom: (key: string) => void } = $props();
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const cards = $derived(data.goals.filter(g => g.pulse));
  const built = $derived(cards.some(g => g.repository === 'ac') ? data.installed : null);
</script>

{#if cards.length}
  <section class="goals board-section" aria-label="Goals" data-destination="goals">
    <p class="head section-title"><strong>Goals</strong><span class="count">{cards.filter(g => !g.closed).length}</span></p>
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
  .count { color: var(--dim); }
  .goal { padding-block: var(--g1) 0; }
  .goal-head { margin: 0; font-weight: 700; overflow-wrap: anywhere; }
  .goal-head a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
  .repo { margin-left: var(--g2); font-size: var(--fs-ui); color: var(--dim); font-weight: 400; }
  .installed { margin: var(--g1) 0 0; font-size: var(--fs-ui); color: var(--dim); overflow-wrap: anywhere; }
</style>
