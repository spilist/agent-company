<script lang="ts">
  import { terminalLink, type Thread, type Workspace } from './workspace.ts';
  let { data, thread }: { data: Workspace; thread: Thread } = $props();
  let large = $state(false);
  const address = $derived(terminalLink(data, thread));
</script>
{#if address}
  <section aria-label="Terminal" class="terminal" class:large>
    <p><button aria-pressed={large} onclick={() => large = !large}>{large ? 'Show the conversation' : 'Enlarge the terminal'}</button><a href={address} target="_blank" rel="noreferrer">Open this terminal in overlord</a></p>
    <iframe title="Terminal of this conversation's session" src={address} allow="clipboard-read; clipboard-write"></iframe>
  </section>
{/if}
<style>
  .terminal { margin-top: 12px; display: flex; flex-direction: column; }
  p { margin: 0; padding: 4px 8px; display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 12px; }button { font-size: 12px; min-height: 32px; }
  iframe { width: 100%; height: clamp(300px, 48dvh, 560px); border: 1px solid #ddd; }
  @media (min-width: 651px) { button { display: none; } }
  @media (max-width: 650px) { .large { position: absolute; inset: 0; z-index: 1; margin: 0; background: #fff; }.large iframe { flex: 1; height: auto; min-height: 0; } }
</style>
