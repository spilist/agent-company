<script lang="ts">
  import { onMount } from 'svelte';
  import { embedAddress, frameSignal, overlordAddress, terminals, type TerminalTarget } from './terminal.svelte.ts';
  import Notice from './Notice.svelte';
  // Overlord's own terminal screen in a frame of its own origin: it takes the keys, and this page only sees which pane it shows.
  let { page, target, here, onclose }: { page: string; target: TerminalTarget; here: string; onclose: () => void } = $props();
  let frame: HTMLIFrameElement | undefined = $state();
  let attempt = $state(0);
  let phase = $state<'waiting' | 'booted' | 'ready' | 'missing' | 'unreachable' | 'silent'>('waiting');
  let reason = $state('');
  const at = $derived(terminals.shown ?? target);
  const address = $derived(embedAddress(page, target));
  // A new pane or a retry builds a new frame: setting `src` on the old one would add a step to the browser's back history.
  const identity = $derived({ target, attempt });
  $effect(() => {
    void identity;
    phase = 'waiting'; reason = '';
    const timer = setTimeout(() => { if (phase === 'waiting') phase = 'silent'; }, 8000);
    return () => clearTimeout(timer);
  });
  onMount(() => {
    const listen = (event: MessageEvent) => {
      const signal = frameSignal(event, page, frame?.contentWindow);
      if (!signal) return;
      if (signal.state === 'back') { onclose(); return; }
      if (signal.state === 'booted') { if (phase === 'waiting' || phase === 'silent') phase = 'booted'; return; }
      // A swipe inside the frame changes the pane, so every word about a pane moves the heading to it.
      const { host, pane } = signal.target, moved = !!host && (host !== at.host || pane !== at.pane);
      if (moved || (host && signal.state === 'ready')) terminals.shown = signal.target;
      if (signal.state === 'opening') { if (moved || phase === 'silent') phase = 'booted'; return; }
      phase = signal.state;
      if (signal.state === 'unreachable') reason = signal.reason;
    };
    window.addEventListener('message', listen);
    return () => window.removeEventListener('message', listen);
  });
</script>
<section class="terminal-panel" aria-label="Terminal">
  <header>
    <h2 title={`${at.host} ${at.pane}`}><b>{at.host}</b> <span>{at.label || at.pane}</span>{#if at.label}<small>{at.pane}</small>{/if}</h2>
    <button type="button" onclick={onclose}>Close</button>
  </header>
  {#if phase === 'waiting' || phase === 'booted'}<Notice id="terminal-opening" class="terminal-panel-line terminal-status">Opening {at.host} {at.pane}…</Notice>
  {:else if phase === 'missing'}<Notice id="terminal-missing" class="terminal-panel-line">This window is not open on {at.host} now. Choose it again from Terminals.</Notice>
  {:else if phase === 'unreachable'}<Notice id="terminal-unreachable" class="terminal-panel-line">{at.host} is not answering{reason ? `: ${reason}` : ''}.</Notice>
  {:else if phase === 'silent'}<Notice id="terminal-silent" class="terminal-panel-line">The terminal did not open here. Overlord on this machine is not answering, is older than AC, or is not configured with this board's address. <button type="button" onclick={() => attempt++}>Retry</button> <a href={overlordAddress(page, at, here)}>Open in Overlord</a></Notice>{/if}
  {#key identity}<iframe bind:this={frame} title={`Terminal ${target.host} ${target.pane}`} src={address} inert={phase === 'missing'} allow="clipboard-read; clipboard-write" sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox allow-downloads"></iframe>{/key}
</section>
<style>
  /* Absolute inside its grid area, so the conversation pane keeps its own cell under it. */
  .terminal-panel { position: absolute; inset: 0; grid-area: 1 / 2 / -1 / -1; z-index: 30; display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--bg); border-left: 1px solid var(--line-strong); }
  @media (max-width: 899px) { .terminal-panel { grid-area: 1 / 1 / -1 / -1; border-left: 0; padding-top: var(--space-inset-top); } }
  header { flex: none; display: flex; align-items: center; gap: var(--g3); padding: var(--g1) var(--g3); border-bottom: 1px solid var(--line); }
  h2 { flex: 1; min-width: 0; margin: 0; font: 400 var(--fs-ui) var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  h2 small { margin-left: var(--g2); color: var(--dim); }
  header button { flex: none; min-height: var(--tap); padding: var(--g1) var(--g4); font-size: var(--fs-ui); }
  :global(.terminal-panel-line) { flex: none; margin: 0; padding: var(--g2) var(--g3); font-size: var(--fs-ui); overflow-wrap: anywhere; }
  :global(.terminal-panel-line.terminal-status) { color: var(--dim); }
  :global(.terminal-panel-line[role="alert"]) { color: var(--need); background: var(--need-bg); }
  :global(.terminal-panel-line button), :global(.terminal-panel-line a) { min-height: var(--tap); font-size: var(--fs-ui); }
  iframe { flex: 1; width: 100%; min-height: 0; border: 0; background: var(--bg); }
</style>
