<script lang="ts">
  import { onMount } from 'svelte';
  import { isLandingRecord, terminalLink, type Thread, type Workspace } from './workspace.ts';
  import { terminals } from './terminal.svelte.ts';
  import Notice from './Notice.svelte';
  let { data, thread, here, root, token, disabled }: { data: Workspace; thread: Thread; here: string; root: string; token: string; disabled: boolean } = $props();
  const receiver = $derived(terminalLink(data, thread, here));
  const shown = $derived(data.panes?.[thread.id]);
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
      // A closed or replaced conversation must not open a terminal when a late answer arrives.
      if (!active) return;
      localStorage.removeItem(storageKey);
      uncertain = false;
      terminals.open({ host: result.host, pane: result.pane, label: 'Temporary terminal' });
    } catch { uncertain = true; } finally { opening = false; }
  }
  let error = $state('');
  let copiedCommand = $state('');
  let copiedRevision = $state(0);
  let errorCommand = $state('');
  const command = $derived.by(() => {
    for (const comment of data.comments.filter(c => c.thread === thread.id && c.actor !== 'commander' && !isLandingRecord(c)).toReversed()) {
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
    try { await navigator.clipboard.writeText(value); if (command === value) { copiedCommand = value; copiedRevision++; error = ''; errorCommand = ''; } }
    catch { if (command === value) { copiedCommand = ''; errorCommand = value; error = 'Copy failed. Select the command to copy it.'; } }
  }
  let lastCommand: string | undefined;
  $effect(() => {
    if (lastCommand !== undefined && command !== lastCommand) { copiedCommand = ''; error = ''; errorCommand = ''; }
    lastCommand = command;
  });
</script>
{#if receiver}
  <a class="terminal" aria-label="Open the terminal" title="Open the receiver’s terminal" href={receiver} onclick={e => { if (shown && !(e.metaKey || e.ctrlKey || e.shiftKey)) { e.preventDefault(); terminals.open({ host: shown.host, pane: shown.pane, label: '' }); } }}>Terminal</a>
{:else if data.actor === 'commander' && data.overlord}
  <button class="terminal" aria-label="Open terminal" title="Open a temporary terminal on this machine" onclick={openTerminal} aria-busy={opening} disabled={disabled || opening}>{opening ? 'Opening…' : 'Terminal'}</button>
{/if}
{#if command}<div class="command"><span>Terminal command</span><code>{command}</code><button onclick={copy}>{copiedCommand === command ? 'Copied' : 'Copy'}</button>{#if copiedCommand === command}<Notice id="terminal-command-copied" tag="span" class="terminal-command-status" revision={copiedRevision} onclear={() => copiedCommand = ''}>Copied</Notice>{/if}</div>{/if}
{#if uncertain}<Notice id="terminal-open-uncertain" class="terminal-command-notice">A window may have opened. <button type="button" onclick={() => terminals.list()}>Check Terminals</button> before opening another.</Notice>{/if}
{#if openingError}<Notice id="terminal-open-error" class="terminal-command-notice">{openingError}</Notice>{/if}
{#if error && errorCommand === command}<Notice id="terminal-command-copy-failed" class="terminal-command-notice">{error}</Notice>{/if}
<style>
  .terminal { grid-column: 2; grid-row: 1; display: inline-flex; align-items: center; text-decoration: none; background: var(--row); border-radius: var(--r); color: var(--fg); }
  button, .terminal { min-height: var(--tap); padding: var(--g1) var(--g3); font-size: var(--fs-ui); }
  .command { grid-column: 1 / -1; font-size: var(--fs-ui); }
  :global(.terminal-command-notice) { grid-column: 1 / -1; flex-basis: 100%; margin: 0; font-size: var(--fs-ui); color: var(--need); overflow-wrap: anywhere; }
  :global(.terminal-command-status) { position: absolute; inset: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; pointer-events: none; }
  .command { display: flex; align-items: center; flex-wrap: wrap; gap: var(--g2); }
  code { flex: 1 1 180px; min-width: 0; max-width: 100%; max-height: 6em; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
</style>
