<script lang="ts">
  import { isLandingRecord, terminalLink, type Thread, type Workspace } from './workspace.ts';
  import { terminals } from './terminal.svelte.ts';
  import Notice from './Notice.svelte';
  let { data, thread, here }: { data: Workspace; thread: Thread; here: string } = $props();
  const receiver = $derived(terminalLink(data, thread, here));
  const shown = $derived(data.panes?.[thread.id]);
  let error = $state('');
  let copiedCommand = $state('');
  let copiedRevision = $state(0);
  let errorCommand = $state('');
  const found = $derived.by(() => {
    for (const comment of data.comments.filter(c => c.thread === thread.id && c.actor !== 'commander' && !isLandingRecord(c)).toReversed()) {
      const line = /^[ \t]*사령관이 터미널에서 할 일[ \t]*:[ \t]*/m.exec(comment.body);
      if (!line) continue;
      const rest = comment.body.slice(line.index + line[0].length).replace(/^[ \t]*\r?\n[ \t]*/, '');
      const fenced = /^```[^\r\n]*\r?\n([\s\S]*?)\r?\n```/.exec(rest);
      const value = fenced ? fenced[1] : rest.split(/\r?\n/, 1)[0].trim().replace(/^`([^`]+)`$/, '$1');
      if (value) return { value, cut: comment.preview === true && comment.body.endsWith('…') };
    }
    return { value: '', cut: false };
  });
  const command = $derived(found.value);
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
{/if}
{#if command}<div class="command"><span>Terminal command</span><code>{command}</code>{#if !found.cut}<button onclick={copy}>{copiedCommand === command ? 'Copied' : 'Copy'}</button>{/if}{#if copiedCommand === command}<Notice id="terminal-command-copied" tag="span" class="terminal-command-status" revision={copiedRevision} onclear={() => copiedCommand = ''}>Copied</Notice>{/if}</div>{/if}
{#if error && errorCommand === command}<Notice id="terminal-command-copy-failed" class="terminal-command-notice">{error}</Notice>{/if}
<style>
  .terminal { grid-column: 2; grid-row: 1; display: inline-flex; align-items: center; text-decoration: none; background: var(--row); border-radius: var(--r); color: var(--fg); }
  .terminal { min-height: var(--tap); padding: var(--g1) var(--g3); font-size: var(--fs-ui); }
  .command { grid-column: 1 / -1; font-size: var(--fs-ui); }
  :global(.terminal-command-notice) { grid-column: 1 / -1; flex-basis: 100%; margin: 0; font-size: var(--fs-ui); color: var(--need); overflow-wrap: anywhere; }
  :global(.terminal-command-status) { position: absolute; inset: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; pointer-events: none; }
  .command { display: flex; align-items: center; flex-wrap: wrap; gap: var(--g2); }
  code { flex: 1 1 180px; min-width: 0; max-width: 100%; max-height: 6em; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
</style>
