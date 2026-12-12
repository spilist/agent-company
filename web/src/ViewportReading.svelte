<script lang="ts">
  import { onMount } from 'svelte';

  let probe: HTMLSpanElement;
  let reading = $state('');
  onMount(() => {
    const vv = window.visualViewport;
    function measure() {
      const shell = probe.closest('.shell')?.getBoundingClientRect();
      const style = getComputedStyle(probe);
      const visual = vv ? `${Math.round(vv.height)} at ${Math.round(vv.offsetTop)}` : 'unavailable';
      reading = `Screen ${screen.width}×${screen.height}, inner ${innerHeight}, visual ${visual}, vh ${style.height}, dvh ${style.maxHeight}, safe top ${style.paddingTop}, bottom ${style.paddingBottom}, shell ${shell ? Math.round(shell.bottom) : 'unavailable'}`;
    }
    measure();
    window.addEventListener('resize', measure);
    vv?.addEventListener('resize', measure);
    return () => {
      window.removeEventListener('resize', measure);
      vv?.removeEventListener('resize', measure);
    };
  });
</script>

<h3>Viewport</h3>
<span hidden bind:this={probe}></span>
<code>{reading}</code>

<style>
  /* A hidden element exposes the independent computed lengths without adding a scrollable box. */
  span { height: 100vh; max-height: 100dvh; padding-block: var(--space-inset-top) var(--space-inset); }
</style>
