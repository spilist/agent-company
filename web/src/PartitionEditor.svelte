<script lang="ts">
  import type { Comment, PartitionSpan, Submit, Workspace } from './workspace.ts';
  let { data, message, send, disabled }: { data: Workspace; message: Comment; send: Submit; disabled: boolean } = $props();
  type Piece = { text: string; kind: PartitionSpan['kind']; reference: string; reason: string; cursor: number };
  let open = $state(false);
  let pieces = $state<Piece[]>([]);
  let sourceDigest = $state('');
  let previous = $state<string | null>(null);
  let problem = $state('');
  const latest = $derived((data.message_partitions ?? []).filter(p => p.source === message.id).at(-1));
  const digest = $derived(message.amended?.digest ?? message.source.snapshot);
  const stale = $derived(open && (digest !== sourceDigest || (latest?.id ?? null) !== previous));
  const works = $derived(data.interpretations.filter(i => i.thread === message.thread && i.kind === 'work'));
  const replies = $derived(data.comments.filter(c => c.thread === message.thread && c.actor !== 'commander' && c.body.trim()));
  const promises = $derived((data.promises ?? []).filter(p => p.source === message.id && p.source_digest === digest));
  const textOf = (start: number, end: number) => new TextDecoder().decode(new TextEncoder().encode(message.body).slice(start, end));
  function begin() {
    sourceDigest = digest; previous = latest?.id ?? null; problem = '';
    pieces = latest?.current ? latest.spans.map(s => ({ text: textOf(s.start, s.end), kind: s.kind, reference: s.reference ?? '', reason: s.reason ?? '', cursor: 0 })) : [{ text: message.body, kind: 'unknown', reference: '', reason: '', cursor: 0 }];
    open = true;
  }
  function split(index: number) {
    const piece = pieces[index], pos = piece.cursor;
    if (pos <= 0 || pos >= piece.text.length || /[\uD800-\uDBFF]/.test(piece.text[pos - 1]) && /[\uDC00-\uDFFF]/.test(piece.text[pos])) { problem = 'Place the cursor between characters inside this part.'; return; }
    problem = '';
    pieces.splice(index, 1, { ...piece, text: piece.text.slice(0, pos), cursor: 0 }, { text: piece.text.slice(pos), kind: 'unknown', reference: '', reason: '', cursor: 0 });
  }
  function merge(index: number) {
    pieces.splice(index, 2, { text: pieces[index].text + pieces[index + 1].text, kind: 'unknown', reference: '', reason: '', cursor: 0 });
    problem = '';
  }
  async function save() {
    if (stale) { problem = 'The message or its interpretation changed. Reopen the editor to use the latest version.'; return; }
    if (pieces.some(p => p.kind !== 'unknown' && !p.reference || p.kind === 'declined' && !p.reason.trim())) { problem = 'Choose a destination for each part and give a reason for each refusal.'; return; }
    let cursor = 0;
    const spans = pieces.map(p => { const start = cursor; cursor += new TextEncoder().encode(p.text).length; return { start, end: cursor, kind: p.kind, reference: p.kind === 'unknown' ? null : p.reference, reason: p.kind === 'declined' ? p.reason.trim() : null }; });
    if (await send({ operation: 'partition', thread: message.thread, source: message.id, digest: sourceDigest, previous, spans })) open = false;
  }
</script>
{#if !open}
  {#if message.images?.length}<p class="hint">Text-only interpretation is unavailable for messages with images.</p>
  {:else if message.body}<button class="start" type="button" disabled={disabled} onclick={begin}>{latest?.current ? 'Edit interpretation' : 'Interpret message'}</button>{/if}
{:else}
  <form aria-label="Interpret message" onsubmit={e => { e.preventDefault(); void save(); }}>
    <p>Place the cursor inside a part and split it. Choose what happened to each part; use unknown where it is unclear.</p>
    {#each pieces as piece, index}
      <fieldset><legend>Part {index + 1}</legend>
        <label>Message text <textarea readonly rows="3" value={piece.text} onselect={e => piece.cursor = e.currentTarget.selectionStart} onkeyup={e => piece.cursor = e.currentTarget.selectionStart} onclick={e => piece.cursor = e.currentTarget.selectionStart}></textarea></label>
        <div class="actions"><button type="button" onclick={() => split(index)} disabled={pieces.length >= 128}>Split at cursor</button>{#if index < pieces.length - 1}<button type="button" onclick={() => merge(index)}>Merge with next</button>{/if}</div>
        <label>Outcome <select bind:value={piece.kind} onchange={() => { piece.reference = ''; piece.reason = ''; }}><option value="unknown">Unknown</option><option value="work">Work</option><option value="answered">Answer</option><option value="promise">Promise</option><option value="declined">Not doing</option></select></label>
        {#if piece.kind !== 'unknown'}<label>Destination <select bind:value={piece.reference}><option value="">Choose a destination</option>{#if piece.kind === 'work'}{#each works as work}<option value={work.object}>{data.journal.tasks.find(t => t.id === work.object)?.revisions.at(-1)?.title ?? work.object}</option>{/each}{:else if piece.kind === 'promise'}{#each promises as promise}<option value={promise.id}>{promise.body}</option>{/each}{:else}{#each replies as reply}<option value={reply.id}>{reply.body}</option>{/each}{/if}</select></label>{/if}
        {#if piece.kind === 'declined'}<label>Reason <input bind:value={piece.reason} /></label>{/if}
      </fieldset>
    {/each}
    {#if stale}<p role="alert">The message or its interpretation changed. Cancel and reopen to use the latest version.</p>{:else if problem}<p role="alert">{problem}</p>{/if}
    <div class="actions"><button type="submit" disabled={disabled || stale}>Save interpretation</button><button type="button" onclick={() => open = false}>Cancel</button></div>
  </form>
{/if}
<style>
  .start { padding: 4px 8px; text-decoration: underline; } .hint { color: var(--fg-muted); font-size: var(--fs-ui); } form { border: 1px solid var(--line-strong); padding: 10px; margin: 8px 0; display: grid; gap: 8px; font-size: var(--fs-ui); } form p { margin: 0; } fieldset { min-width: 0; display: grid; gap: 8px; border: 1px solid var(--line); } label { display: grid; gap: 4px; } textarea, select, input { width: 100%; max-width: 100%; font: inherit; } textarea { resize: vertical; white-space: pre-wrap; } .actions { display: flex; flex-wrap: wrap; gap: 8px; } button { font-size: var(--fs-ui); } @media (max-width: 650px), (pointer: coarse) { button, select, input { min-height: var(--tap); } textarea, select, input { font-size: var(--fs-input); } }
</style>
