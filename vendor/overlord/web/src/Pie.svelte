<script lang="ts">
  let { fill, color, label }: { fill: number; color?: string; label: string } = $props();
</script>

<span class="pie" style:--remaining={`${fill}%`} style:color role="img" aria-label={label}></span>

<style>
 .pie { display:inline-block; flex:0 0 calc(11px * var(--ui-scale, 1)); width:calc(11px * var(--ui-scale, 1)); height:calc(11px * var(--ui-scale, 1)); border-radius:50%; align-self:center; background:conic-gradient(currentColor var(--remaining),var(--tone-57-10-a19) 0); box-shadow:inset 0 0 0 .5px currentColor; transition:color .3s linear; }
</style>
