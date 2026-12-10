<script lang="ts">
  import type { Thread, Workspace } from './workspace.ts';
  let { data, thread }: { data: Workspace; thread: Thread } = $props();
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
{#if command}
  <div class="terminal-action"><span>Terminal command</span><code>{command}</code><button onclick={copy}>{copiedCommand === command ? 'Copied' : 'Copy'}</button>
    {#if error && errorCommand === command}<p role="alert">{error}</p>{/if}
  </div>
{/if}
<style>
  .terminal-action { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; margin: 4px 12px; font-size: var(--fs-ui); }
  button { min-height: var(--tap); padding: 4px 10px; }
  code { flex: 1 1 180px; min-width: 0; max-width: 100%; max-height: 6em; overflow: auto; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  p { flex-basis: 100%; margin: 0; color: var(--need); overflow-wrap: anywhere; }
</style>
