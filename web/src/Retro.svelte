<script lang="ts">
  import { type Workspace } from './workspace.ts';
  let { data, open }: { data: Workspace; open: (thread: string) => void } = $props();
</script>

<section class="retro" aria-label="Daily retro">
  <h2>Daily retro · Every {data.retro.time_kst} KST · every {data.retro.period_hours}h</h2>
  {#if data.retro.latest}
    <p class="window">{data.retro.latest.window_start} ~ {data.retro.latest.window_end}(UTC)</p>
    <p class="proposal">{data.retro.latest.next_proposal}</p>
    <button onclick={() => open(data.retro.latest!.thread)}>Open the latest retro ↗</button>
  {:else}
    <p class="window">No retro yet. The first one appears at {data.retro.time_kst} KST.</p>
  {/if}
</section>

<style>
  .retro { border: 1px solid var(--line-strong); border-left: 6px solid var(--fg); border-radius: var(--r-l); padding: 8px 10px; margin: 12px 0; background: var(--surface); }
  h2 { font-size: var(--fs-read); margin: 0 0 6px; }
  .window, .proposal { margin: 2px 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .window { color: var(--dim); }
  button { background: none; color: var(--fg); text-decoration: underline; padding: 4px 0; font-size: var(--fs-ui); }
</style>
