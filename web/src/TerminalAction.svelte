<script lang="ts">
  import { onMount } from 'svelte';
  import type { Thread, Workspace } from './workspace.ts';
  let { data, thread, here, root, token, disabled }: { data: Workspace; thread: Thread; here: string; root: string; token: string; disabled: boolean } = $props();
  let opening = $state(false);
  let uncertain = $state(false);
  let openingError = $state('');
  const storageKey = $derived(`ac.terminal.uncertain.${thread.id}`);
  let active = false;
  onMount(() => { active = true; try { uncertain = !!localStorage.getItem(storageKey); } catch { uncertain = true; } return () => { active = false; }; });
  async function openTerminal() {
    if (opening || disabled || !data.overlord) return;
    const key = crypto.randomUUID();
    // Save before sending so a lost browser response or reload cannot conceal an uncertain creation.
    try { localStorage.setItem(storageKey, key); } catch { openingError = 'Cannot save the opening request on this device.'; return; }
    opening = true; uncertain = true; openingError = '';
    try {
      const response = await fetch(`${root.replace(/\/$/, '')}/api/terminal-open`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body: JSON.stringify({ key, thread: thread.id }), signal: AbortSignal.timeout(15000) });
      if (response.status === 409) {
        const refusal = await response.json().catch(() => ({}));
        localStorage.removeItem(storageKey); uncertain = false;
        openingError = typeof refusal.error === 'string' ? refusal.error : 'This conversation cannot open a terminal here.';
        return;
      }
      if (!response.ok) throw new Error('unavailable');
      const result = await response.json();
      if (result.status !== 'opened' || typeof result.host !== 'string' || !result.host || typeof result.pane !== 'string' || !/^%[0-9]+$/.test(result.pane)) throw new Error('uncertain');
      // A closed or replaced conversation must not redirect the user when a late answer arrives.
      if (!active) return;
      localStorage.removeItem(storageKey);
      uncertain = false;
      location.href = `${data.overlord}/t/${encodeURIComponent(result.host)}/${encodeURIComponent(result.pane.slice(1))}?from=${encodeURIComponent(here)}`;
    } catch { uncertain = true; } finally { opening = false; }
  }
  let error = $state('');
  let copiedCommand = $state('');
  let errorCommand = $state('');
  const command = $derived.by(() => {
    for (const comment of data.comments.filter(c => c.thread === thread.id && c.actor !== 'commander').toReversed()) {
      const found = /^[ \t]*사령관이 터미널에서 할 일[ \t]*:[ \t]*/m.exec(comment.body);
      if (!found) continue;
      const rest = comment.body.slice(found.index + found[0].length).replace(/^[ \t]*\r?\n[ \t]*/, '');
      const fenced = /^```[^\r\n]*\r?\n([\s\S]*?)\r?\n```/.exec(rest);
      const line = rest.split(/\r?\n/, 1)[0].trim();
      const value = fenced ? fenced[1] : line.replace(/^`([^`]+)`$/, '$1');
      if (value) return value;
    }
    return '';
  });
  async function copy() {
    const value = command;
    try { await navigator.clipboard.writeText(value); if (command === value) { copiedCommand = value; error = ''; } }
    catch { if (command === value) { copiedCommand = ''; errorCommand = value; error = 'Copy failed. Select the command to copy it.'; } }
  }
</script>
{#if (data.actor === 'commander' && data.overlord) || command}
  <div class="terminal-action">
    {#if data.actor === 'commander' && data.overlord}
      <button onclick={openTerminal} disabled={disabled || opening}>{opening ? 'Opening…' : 'Open terminal'}</button><span>This machine only</span>
    {/if}
    {#if command}<span>Terminal command</span><code>{command}</code><button onclick={copy}>{copiedCommand === command ? 'Copied' : 'Copy'}</button>{/if}
    {#if uncertain}<p role="alert">A window may have opened. <a href={data.overlord}>Check Overlord</a> before opening another.</p>{/if}
    {#if openingError}<p role="alert">{openingError}</p>{/if}
    {#if error && errorCommand === command}<p role="alert">{error}</p>{/if}
  </div>
{/if}
<style>
  .terminal-action { display: flex; align-items: center; flex-wrap: wrap; gap: var(--g2); margin: var(--g1) var(--g5); font-size: var(--fs-ui); }
  button { min-height: var(--tap); padding: var(--g1) var(--g4); }
  code { flex: 1 1 180px; min-width: 0; max-width: 100%; max-height: 6em; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  p { flex-basis: 100%; margin: 0; color: var(--need); overflow-wrap: anywhere; }
</style>
