<script lang="ts">
  import { type Workspace } from './workspace.ts';
  let { data, open }: { data: Workspace; open: (thread: string) => void } = $props();
</script>

<section class="retro board-card" aria-label="Daily retro">
  <h2>Daily retro</h2>
  {#if data.retro.latest}
    <p class="window">{data.retro.latest.window_start} ~ {data.retro.latest.window_end}(UTC)</p>
    <button onclick={() => open(data.retro.latest!.thread)}>Open the latest retro ↗</button>
  {:else}
    <p class="window">No retro yet.</p>
  {/if}
</section>

<style>
  .retro { border-left: 6px solid var(--fg); margin: var(--g5) 0; }
  h2 { font-size: var(--fs-read); margin: 0 0 var(--g2); }
  .window { margin: var(--g0) 0; font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .window { color: var(--dim); }
  button { background: none; color: var(--fg); text-decoration: underline; padding: var(--g1) 0; font-size: var(--fs-ui); }
</style>
