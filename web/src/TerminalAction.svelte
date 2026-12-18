<script lang="ts">
  import { isLandingRecord, terminalLink, type Thread, type Workspace } from './workspace.ts';
  import { terminals } from './terminal.svelte.ts';
  let { data, thread, here }: { data: Workspace; thread: Thread; here: string } = $props();
  // The header offers a terminal only when this conversation's receiver has a screen attached to it.
  const receiver = $derived(terminalLink(data, thread, here));
  const shown = $derived(data.panes?.[thread.id]);
  let error = $state('');
  let copiedCommand = $state('');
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
    try { await navigator.clipboard.writeText(value); if (command === value) { copiedCommand = value; error = ''; } }
    catch { if (command === value) { copiedCommand = ''; errorCommand = value; error = 'Copy failed. Select the command to copy it.'; } }
  }
</script>
{#if receiver}
  <a class="terminal" aria-label="Open the terminal" title="Open the receiver’s terminal" href={receiver} onclick={e => { if (shown && !(e.metaKey || e.ctrlKey || e.shiftKey)) { e.preventDefault(); terminals.open({ host: shown.host, pane: shown.pane, label: '' }); } }}>Terminal</a>
{/if}
{#if command}<div class="command"><span>Terminal command</span><code>{command}</code><button onclick={copy}>{copiedCommand === command ? 'Copied' : 'Copy'}</button></div>{/if}
{#if error && errorCommand === command}<p role="alert">{error}</p>{/if}
<style>
  .terminal { grid-column: 2; grid-row: 1; display: inline-flex; align-items: center; text-decoration: none; background: var(--row); border-radius: var(--r); color: var(--fg); }
  .terminal { min-height: var(--tap); padding: var(--g1) var(--g3); font-size: var(--fs-ui); }
  .command, p { grid-column: 1 / -1; font-size: var(--fs-ui); }
  .command { display: flex; align-items: center; flex-wrap: wrap; gap: var(--g2); }
  code { flex: 1 1 180px; min-width: 0; max-width: 100%; max-height: 6em; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  p { flex-basis: 100%; margin: 0; color: var(--need); overflow-wrap: anywhere; }
</style>
