<script lang="ts">
  let { onclick }: { onclick: () => void } = $props();
</script>

<button type="button" aria-label="Hide keyboard" title="Hide keyboard" {onclick}>
  <svg aria-hidden="true" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round">
    <rect x="2" y="3" width="20" height="13" rx="2"/>
    <path d="M5 7h2m2 0h2m2 0h2m2 0h2M5 10h2m2 0h2m2 0h2m2 0h2M7 13h10M8 19l4 3 4-3"/>
  </svg>
</button>

<style>
  button { display: grid; place-items: center; min-height: var(--tap); min-width: var(--tap); flex: none; padding: 0; }
</style>
