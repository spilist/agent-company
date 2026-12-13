<script lang="ts">
  import Squares from './Squares.svelte';
  import type { Goal } from './workspace.ts';
  let { conditions }: { conditions: Goal['work'][number]['conditions'] } = $props();
</script>

<ul class="conditions">{#each conditions as condition}<li><Squares squares={[condition.square]} /><span title={condition.text}>{condition.text}</span></li>{/each}</ul>

<style>
  .conditions { list-style: none; padding: 0; margin: var(--g2) 0; display: grid; gap: var(--g1); font-size: var(--fs-ui); }
  .conditions li { display: grid; grid-template-columns: 1em minmax(0, 1fr); gap: var(--g2); align-items: center; }
  .conditions li span:last-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
