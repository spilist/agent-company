<script lang="ts">
  import type { PartitionSpan, Submit, Workspace } from './workspace.ts';
  type Proposal = { id: string; digest: string; current: boolean; source_text: string; spans: PartitionSpan[] };
  type Input = { id: number; text: string; digest: string; partition: Proposal | null };
  let { data, input, session, send, disabled, saved }: { data: Workspace; input: Input; session: string; send: Submit; disabled: boolean; saved: () => void } = $props();
  type Piece = { text: string; kind: PartitionSpan['kind']; reference: string; reason: string; cursor: number };
  let open = $state(false), problem = $state('');
  let sourceDigest = $state(''), previous = $state<string | null>(null), pieces = $state<Piece[]>([]);
  const stale = $derived(open && (input.digest !== sourceDigest || (input.partition?.id ?? null) !== previous));
  const textOf = (start: number, end: number) => new TextDecoder().decode(new TextEncoder().encode(input.text).slice(start, end));
  const destination = (kind: string, reference: string) => kind === 'work' ? data.journal.tasks.find(t => t.id === reference)?.revisions.at(-1)?.title ?? reference : kind === 'promise' ? (data.promises ?? []).find(p => p.id === reference)?.body ?? reference : data.comments.find(c => c.id === reference)?.body ?? reference;
  function begin() {
    sourceDigest = input.digest; previous = input.partition?.id ?? null; problem = '';
    pieces = input.partition?.current ? input.partition.spans.map(s => ({ text: textOf(s.start, s.end), kind: s.kind, reference: s.reference ?? '', reason: s.reason ?? '', cursor: 0 })) : [{ text: input.text, kind: 'unknown', reference: '', reason: '', cursor: 0 }];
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
  }
  async function save() {
    if (stale) { problem = 'This input or its interpretation changed. Reopen the editor.'; return; }
    if (pieces.some(p => p.kind !== 'unknown' && !p.reference || p.kind === 'declined' && !p.reason.trim())) { problem = 'Choose a destination and give a reason for each refusal.'; return; }
    let cursor = 0;
    const spans = pieces.map(p => { const start = cursor; cursor += new TextEncoder().encode(p.text).length; return { start, end: cursor, kind: p.kind, reference: p.kind === 'unknown' ? null : p.reference, reason: p.kind === 'declined' ? p.reason.trim() : null }; });
    if (await send({ operation: 'terminal_partition', session, input: input.id, digest: sourceDigest, previous, spans })) { open = false; saved(); }
  }
</script>
{#if input.partition?.current}
  <div class="outcome"><strong>Proposed interpretation</strong>{#each input.partition.spans as span}<p>“{textOf(span.start, span.end)}” · {span.kind}{#if span.reference} · {destination(span.kind, span.reference)}{/if}{#if span.reason} · {span.reason}{/if}</p>{/each}</div>
{:else}<p class="outcome">Coverage of this captured input is unknown.</p>{#if input.partition}<details><summary>Earlier interpretation</summary><p class="outcome">The source or destination changed after this proposal.</p><p class="outcome">{input.partition.source_text}</p></details>{/if}{/if}
<p class="outcome">Sender, branch and association with work remain unknown. This interpretation is a proposal.</p>
{#if !open}<button type="button" disabled={disabled} onclick={begin}>{input.partition?.current ? 'Edit interpretation' : 'Interpret captured input'}</button>
{:else}
  <form aria-label="Interpret captured input" onsubmit={e => { e.preventDefault(); void save(); }}>
    <p>Place the cursor inside a part and split it. Choose a destination or leave it unknown.</p>
    {#each pieces as piece, index}
      <fieldset><legend>Part {index + 1}</legend>
        <label>Input text<textarea readonly rows="3" value={piece.text} onselect={e => piece.cursor = e.currentTarget.selectionStart} onkeyup={e => piece.cursor = e.currentTarget.selectionStart} onclick={e => piece.cursor = e.currentTarget.selectionStart}></textarea></label>
        <div class="actions"><button type="button" onclick={() => split(index)} disabled={pieces.length >= 128}>Split at cursor</button>{#if index < pieces.length - 1}<button type="button" onclick={() => merge(index)}>Merge with next</button>{/if}</div>
        <label>Outcome<select bind:value={piece.kind} onchange={() => { piece.reference = ''; piece.reason = ''; }}><option value="unknown">Unknown</option><option value="work">Work</option><option value="answered">Answer</option><option value="promise">Promise</option><option value="declined">Not doing</option></select></label>
        {#if piece.kind !== 'unknown'}<label>Destination<select bind:value={piece.reference}><option value="">Choose a destination</option>{#if piece.kind === 'work'}{#each data.journal.tasks as task}<option value={task.id}>{task.revisions.at(-1)?.title ?? task.id}</option>{/each}{:else if piece.kind === 'promise'}{#each data.promises ?? [] as promise}<option value={promise.id}>{promise.body}</option>{/each}{:else}{#each data.comments.filter(c => c.actor !== 'commander' && c.body.trim()) as reply}<option value={reply.id}>{reply.body}</option>{/each}{/if}</select></label>{/if}
        {#if piece.kind === 'declined'}<label>Reason<input bind:value={piece.reason} /></label>{/if}
      </fieldset>
    {/each}
    {#if stale}<p role="alert">The input or its interpretation changed. Cancel and reopen.</p>{:else if problem}<p role="alert">{problem}</p>{/if}
    <div class="actions"><button type="submit" disabled={disabled || stale}>Save interpretation</button><button type="button" onclick={() => open = false}>Cancel</button></div>
  </form>
{/if}
<style>
  .outcome { color: var(--fg-muted); font-size: var(--fs-ui); overflow-wrap: anywhere; margin: 4px 0; } .outcome p { margin: 4px 0; } form { border: 1px solid var(--line-strong); padding: 10px; display: grid; gap: 8px; font-size: var(--fs-ui); } fieldset { min-width: 0; display: grid; gap: 8px; } label { display: grid; gap: 4px; } textarea, select, input { width: 100%; max-width: 100%; font: inherit; } textarea { resize: vertical; } .actions { display: flex; flex-wrap: wrap; gap: 8px; } @media (max-width: 650px), (pointer: coarse) { button, select, input { min-height: var(--tap); } textarea, select, input { font-size: var(--fs-input); } }
</style>
