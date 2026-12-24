<script lang="ts">
  import themeInit from '../../static/theme-init.js?url&no-inline';
  import '../tokens.css';
  import { onMount } from 'svelte';
  onMount(() => {
    const device = matchMedia('(prefers-color-scheme: light)');
    const sync = () => document.documentElement.toggleAttribute('data-system-light', device.matches);
    sync();
    device.addEventListener('change', sync);
    return () => device.removeEventListener('change', sync);
  });
  let { children } = $props();
</script>
{#if themeInit}<script src={themeInit}></script>{/if}
{@render children()}
<style>
  @import '../../../vendor/overlord/web/src/theme.css' layer(overlord);
  :global(*) { box-sizing: border-box; -webkit-tap-highlight-color: transparent; }
  :global(body) { margin: 0; font: var(--fs-body)/1.4 var(--sans); color: var(--fg); background: var(--bg); -webkit-text-size-adjust: 100%; }
  :global(button), :global(input), :global(textarea), :global(select) { font: inherit; }
  :global(button) { cursor: pointer; color: var(--fg); background: var(--surface); border: 0; padding: var(--g1) var(--g4); border-radius: var(--r); }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { :global(button:hover) { background: var(--surface-hi); } }
  :global(button:disabled) { opacity: var(--off); cursor: not-allowed; }
  :global(input), :global(textarea), :global(select) { width: 100%; min-width: 0; color: var(--fg); background: var(--bg); border: 1px solid var(--line-strong); border-radius: var(--r); padding: var(--g3) var(--g4); }
  @media (max-width: 650px), (pointer: coarse) { :global(:is(input, textarea, select, [contenteditable])) { font-size: var(--fs-input) !important; } }
  :global(textarea), :global(.prose) { font-family: var(--sans); }
  :global(::placeholder) { color: var(--dim); opacity: 1; }
  :global(label) { display: grid; gap: var(--g1); font-size: var(--fs-ui); color: var(--fg-muted); }
  :global(a) { color: var(--fg); text-decoration: underline; }
  :global(summary) { list-style: none; }
  :global(summary::-webkit-details-marker) { display: none; }
  :global(summary::before) { content: '▸ '; color: var(--dim); }
  :global(details[open] > summary::before) { content: '▾ '; }
  :global(:focus-visible) { outline: 2px solid var(--fg); outline-offset: 2px; }
  :global(.prose) { white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.5; color: var(--prose); }
  :global(.muted) { color: var(--dim); font-size: var(--fs-ui); line-height: 1.5; }
  :global(.primary) { font-weight: 700; box-shadow: inset 0 0 0 2px var(--fg); }
  :global(code) { font-family: var(--mono); overflow-wrap: anywhere; }
</style>
