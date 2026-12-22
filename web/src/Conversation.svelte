<script lang="ts">
  import type { readerLinks } from './readerLinks.ts';
  import LinkedText from './LinkedText.svelte';
  import AnswerInput from './AnswerInput.svelte';
  import QuestionCard from './QuestionCard.svelte';
  import MessageImage from './MessageImage.svelte';
  import LandingRecord from './LandingRecord.svelte';
  import Notice from './Notice.svelte';
  import type { Snippet } from 'svelte';
  import { amending } from './compose.generated.ts';
  import { currentOutcomes, messageOutcomes, outcomeApplies, outcomeText, outcomeSummary, threadReplies } from './replies.ts';
  import { actorName, isControllerNotice, isLandingRecord, pressed, type Comment, type ImageRef, type Outgoing, type Workspace, type Thread, type Submit, type Target } from './workspace.ts';
  let { root, links, repo, receipt, reading, data, thread, outgoing = [], arrived = () => {}, send, disabled, upload, loadImage, loadEvidence, visit }: { links?: ReturnType<typeof readerLinks>; repo?: string | null; receipt?: Snippet<[Comment]>; reading?: { id: string }; root: string; data: Workspace; thread: Thread; outgoing?: Outgoing[]; arrived?: () => void; send: Submit; disabled: boolean; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string>; loadEvidence: (id: string) => Promise<string>; visit: (target: Target) => void } = $props();
  // A reply written on a report card shows on that card, not here: the same
  // words are drawn once.
  const history = $derived(data.comments.filter(c => c.thread === thread.id));
  const replies = $derived(threadReplies(data, history));
  const comments = $derived(history.filter(c => !c.report && !(data.actor === 'commander' && thread.opened_by_commander && isControllerNotice(c))));
  const recorded = $derived([
    ...comments.map(value => ({ kind: 'message' as const, key: `message:${value.id}`, at: value.recorded_at, value })),
    ...(data.terminal_openings ?? []).filter(o => o.thread === thread.id).map(value => ({ kind: 'opening' as const, key: `opening:${value.key}`, at: value.recorded_at, value })),
  ].sort((a, b) => a.at.localeCompare(b.at)));
  const entries = $derived([...recorded, ...outgoing.map(value => ({ kind: 'outgoing' as const, key: `message:${value.id}`, value }))]);
  let editing = $state('');
  let editingDigest = $state('');
  let editNotice = $state('');
  let revision = $state('');
  let editComposing = $state('');
  let editInput = $state<AnswerInput>();
  const digestOf = (message: Comment) => message.amended?.digest ?? message.source.snapshot;
  const editingMessage = $derived(data.comments.find(c => c.id === editing));
  const editChanged = $derived(!!editing && (!editingMessage || editingMessage.preview === true || !editingDigest || digestOf(editingMessage) !== editingDigest));
  function closeEdit() { editing = ''; editingDigest = ''; editNotice = ''; }
  const clock = (at: string) => new Date(at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });

  const partitionFor = (message: Comment) => message.actor === 'commander' && (data.message_partitions ?? []).find(p => p.source === message.id && p.current);
  const answers = (id: string) => data.questions.some(q => q.answer === id || q.recognition?.reviewed?.includes(id) || (q.id === id && q.recognition));
  const outcomeTextFor = (kind: string, reference: string) => outcomeText(data, kind, reference);
  const spanText = (body: string, start: number, end: number) => new TextDecoder().decode(new TextEncoder().encode(body).slice(start, end));
  // An amendment is sent at once: the message is already with the workspace, and only its author may change it. An unchanged text closes the editor and a blank one keeps it open; neither is sent.
  async function amend(body: string) {
    editInput?.flush();
    const current = data.comments.find(c => c.id === editing);
    if (!current || current.preview === true || !editingDigest || digestOf(current) !== editingDigest) {
      editNotice = 'The full current text is not available; reopen this message before saving.';
      return;
    }
    editNotice = '';
    const outcome = amending(answers(editing), !revision.trim(), revision === body);
    if (outcome === 'unchanged' || (outcome === 'accepted' && await send({ operation: 'amend', thread: thread.id, comment: editing, body: revision, expected_digest: editingDigest }))) closeEdit();
  }
  // Every save key saves this edit, and Escape leaves the edit and not the conversation.
  function keyed(e: KeyboardEvent, body: string) {
    if (e.key === 'Escape') { e.preventDefault(); closeEdit(); }
    else if (pressed(e) !== 'nothing') { e.preventDefault(); void amend(body); }
  }
  let known: Set<string> | undefined;
  $effect(() => {
    const keys = new Set(recorded.filter(e => e.kind !== 'message' || !isLandingRecord(e.value)).map(e => e.key));
    if (known && [...keys].some(key => !known!.has(key))) arrived();
    known = keys;
  });
</script>
{#snippet controls(message: Comment)}
  <div class="meta">
    {#if !isLandingRecord(message)}<strong>{actorName(data, message.actor)}</strong><time datetime={message.recorded_at}>{clock(message.recorded_at)}</time>{#if message.amended}<span class="edited">Edited</span>{/if}{#if replies.earlier.has(message.id)}<span class="edited">Earlier text</span>{/if}{#if message.actor === 'commander' || messageOutcomes(data, message.id).length}<span class="outcome-badge" data-outcome={currentOutcomes(data, message.id).map(o => o.kind).join(' ') || 'none'}>{outcomeSummary(data, message.id)}</span>{/if}{/if}
    {#if message.actor === data.actor && editing !== message.id && !answers(message.id) && message.preview !== true}<button class="edit" onclick={() => { editInput?.flush(); editing = message.id; editingDigest = digestOf(message); editNotice = ''; revision = message.body; }}>Edit</button>{/if}
    <details class="message-menu" class:record={isLandingRecord(message)}><summary aria-label="Message options">⋯</summary><div class="source"><strong>Source & receipt</strong><code>{message.id}</code><p class="muted">{message.actor === 'commander' ? 'Original human message' : 'Agent-authored message'} · {message.acknowledged_by.length ? `Recorded for ${message.acknowledged_by.map(a => actorName(data, a)).join(', ')}` : 'No recipient recorded yet'}</p>{#if message.actor === 'commander' && !partitionFor(message)}<p class="muted">No record shows how each part of this message was handled.</p>{/if}<code>{message.source.snapshot}</code></div></details>
  </div>
  {#if editing === message.id}
    <form class="amend" aria-label="Edit sent message" onsubmit={e => { e.preventDefault(); void amend(editingMessage?.body ?? message.body); }}>
      <AnswerInput bind:this={editInput} bind:value={revision} bind:composing={editComposing} label="Edit message" placeholder="" rows={3} onkeydown={e => keyed(e, editingMessage?.body ?? message.body)} />
      {#if editChanged}<p class="muted">The message changed or is still loading; reopen it before saving.</p>{/if}
      {#if editNotice}<p class="muted">{editNotice}</p>{/if}
      <div class="acts"><button type="submit" disabled={editChanged || (!revision.trim() && !editComposing) || (disabled && (revision !== message.body || !!editComposing))}>Save edit</button><button type="button" onclick={() => { editInput?.flush(); closeEdit(); }}>Cancel</button></div>
    </form>
  {/if}
{/snippet}
<section aria-label="Conversation" class="conversation">
  {#if !outgoing.length && !data.comments.some(c => c.thread === thread.id) && !(data.terminal_openings ?? []).some(o => o.thread === thread.id)}<p class="muted">This space is ready for a conversation. The linked work shows above.</p>{/if}
  {#each entries as entry (entry.key)}
    {#if entry.kind === 'message' && isLandingRecord(entry.value)}<LandingRecord {data} record={entry.value} load={loadImage} {controls} editing={editing === entry.value.id} />{:else}
    {@const question = entry.kind === 'message' ? data.questions.find(q => q.id === entry.value.id) : undefined}
    <article class="message" data-entry={entry.key} data-decision-target={question?.id} data-preview={entry.kind === 'message' && entry.value.preview === true ? 'true' : undefined} class:human={entry.kind === 'outgoing' || (entry.kind === 'message' && entry.value.actor === 'commander')}
      class:uncovered={entry.kind === 'message' && entry.value.mark === 'uncovered'}
      aria-label={entry.kind === 'opening' ? 'Terminal opening' : entry.kind === 'outgoing' ? 'Outgoing message' : `Message from ${actorName(data, entry.value.actor)}`}>
    {#if entry.kind === 'message'}
    {@const message = entry.value}
    {@const partition = partitionFor(message)}
    {@const outcomes = messageOutcomes(data, message.id)}
      {@render controls(message)}
      {#if editing !== message.id}
      {#if !message.amended && question?.body_html}<div class="prose body-html" data-sveltekit-reload>{@html links ? links.render(question.body_html, repo ? { repo, path: '' } : undefined, true).html : question.body_html}</div>
      {:else}<p class="prose"><LinkedText text={message.body} {links} {data} {root} {repo} /></p>{/if}
      {/if}
      {@render receipt?.(message)}
      {#if message.amended}<details class="original"><summary>Original · edited <time datetime={message.amended.at}>{clock(message.amended.at)}</time></summary><p class="prose">{message.amended.original}</p></details>{/if}
      {#each message.images ?? [] as image}<MessageImage {image} load={loadImage} />{/each}
      {#if message.actor === 'commander' && partition}
        <div class="outcome"><strong>Proposed interpretation · {actorName(data, partition.actor)}</strong>{#each partition.spans as span}<p>“{spanText(message.body, span.start, span.end)}” · {span.kind}{#if span.reference} · {outcomeTextFor(span.kind, span.reference)}{/if}{#if span.reason} · {span.reason}{/if}</p>{/each}</div>
      {/if}
      {#if outcomes.length}{#each outcomes as outcome}{@const current = !outcome.unassigned && outcomeApplies(message, outcome)}<p class="outcome" data-outcome-detail={outcome.kind} data-current={current}>{#if outcome.unassigned}Not the assigned responder · {:else if !current}Earlier text · {/if}→ {outcomeTextFor(outcome.kind, outcome.reference)}{#if outcome.reason}<br />Reason: {outcome.reason}{/if}</p>{/each}{/if}
      {#if message.actor === 'commander'}
        {#each (data.promises ?? []).filter(p => p.source === message.id) as promise (promise.id)}
          <p class="promise">{actorName(data, promise.actor)} · {promise.status === 'open' ? 'Open' : promise.status === 'fulfilled' ? 'Fulfilled' : 'Withdrawn'} · due {clock(promise.deadline)}{promise.status === 'open' && !promise.checkable ? ' · 확인 불가' : ''}<br />{promise.body}{#if promise.source_digest !== (message.amended?.digest ?? message.source.snapshot)}<br />Source message was edited after this promise.{/if}{#if promise.outcome_reference}<br />Outcome: {promise.outcome_kind} {promise.outcome_reference}{promise.outcome_phase ? ` (${promise.outcome_phase})` : ''}{promise.outcome_holds ? ' · 조건 충족' : ''}{/if}{#if promise.evidence}<br />Evidence: {promise.evidence}{/if}{#if promise.reason}<br />Reason: {promise.reason}{/if}</p>
        {/each}
      {/if}
      {#if question}<QuestionCard {root} {reading} {data} {question} {send} {disabled} {visit} {upload} {loadImage} {loadEvidence} />{/if}
      {#if message.mark === 'uncovered'}<p class="unread">Not covered by the adopted knowledge</p>{:else if message.mark === 'recent'}<p class="unread">New since the last interpretation</p>{/if}
    {:else if entry.kind === 'opening'}
      {@const opening = entry.value}
        <div class="meta"><strong>{actorName(data, opening.actor)}</strong><time datetime={opening.recorded_at}>{clock(opening.recorded_at)}</time></div>
        <p class="prose">{opening.status === 'opened' ? 'Opened a terminal on this machine.' : 'A terminal may have opened on this machine; check Overlord.'}</p>
    {:else}
      {@const item = entry.value}
      <div class="meta"><strong>{actorName(data, data.actor)}</strong><Notice id="message-state" tag="span">{item.label}</Notice></div>
      <p class="prose">{item.command.body}</p>
      {#each item.command.images ?? [] as id}
        {#await loadImage(id)}<span class="muted">Loading…</span>{:then url}<a href={url} target="_blank" rel="noreferrer"><img class="preview" src={url} alt="Attached to this message" /></a>{:catch}<Notice id="image-unavailable-inline" tag="span" class="muted">Image unavailable</Notice>{/await}
      {/each}
    {/if}
    </article>
    {/if}
  {/each}
</section>
<style>
  .preview { width: var(--width-thumb); height: 56px; object-fit: cover; margin: var(--g1); }
  .outcome { color: var(--fg-muted); font-size: var(--fs-ui); overflow-wrap: anywhere; margin: var(--g1) 0; }
  .outcome-badge { margin-left: auto; padding: 0 var(--g2); border-radius: var(--r-l); background: var(--row); font-size: var(--fs-meta); font-weight: 700; color: var(--fg); white-space: nowrap; }
  .outcome-badge[data-outcome='none'] { color: var(--dim); font-weight: 400; background: transparent; }
  .outcome-badge[data-outcome='declined'] { color: var(--need); background: var(--need-bg); }
  .promise { border-left: 2px solid var(--line-strong); padding-left: var(--g3); font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .body-html :global(p) { margin: var(--g3) 0; }
  .body-html :global(ol), .body-html :global(ul) { padding-inline-start: var(--g6); margin-block: var(--g2); }
  .body-html :global(table) { border-collapse: collapse; display: block; max-width: 100%; overflow-x: auto; }
  .body-html :global(td), .body-html :global(th) { border: 1px solid var(--line-strong); padding: var(--g1) var(--g3); }
  .message { margin: 0; padding: var(--g2) 0; border-bottom: 1px solid var(--line); }.human { border-left: 3px solid var(--fg-muted); padding-left: var(--g3); }.uncovered { border-left: 3px solid var(--line-strong); padding-left: var(--g3); }.meta { display: flex; justify-content: flex-start; align-items: baseline; flex-wrap: wrap; gap: var(--g4); font-size: var(--fs-ui); color: var(--fg-muted); }.human .meta { color: var(--fg); }time { order: -1; font-size: var(--fs-ui); color: var(--dim); font-variant-numeric: tabular-nums; }.prose { font-size: var(--fs-read); line-height: 1.5; margin: 0; overflow-wrap: anywhere; }.unread { color: var(--fg); text-decoration: underline; font-size: var(--fs-ui); margin: var(--g2) 0 0; }details { margin-top: 0; font-size: var(--fs-meta); color: var(--dim); }summary { cursor: pointer; }code { display: block; font-size: var(--fs-ui); overflow-wrap: anywhere; margin-top: var(--g2); }
  .message-menu { position: relative; margin-left: auto; }.message-menu summary { display: block; list-style: none; cursor: pointer; font-size: var(--fs-read); padding: 0 var(--g3); }.message-menu summary::-webkit-details-marker { display: none; }.message-menu > summary::before { content: none; }.source { position: absolute; right: 0; z-index: 5; width: var(--width-source); padding: var(--g4); background: var(--bg); border: 1px solid var(--line-strong); box-shadow: var(--popover-shadow); overflow-wrap: anywhere; }.source p { margin: var(--g2) 0; }
  .record .source { position: static; max-width: 100%; }.record summary { width: var(--tap); margin-left: auto; }
  .edited { color: var(--fg-muted); font-weight: 600; }.edit { background: none; color: var(--fg); text-decoration: underline; font-size: var(--fs-ui); padding: 0 var(--g1); }.amend :global(textarea) { min-height: 72px; font-size: var(--fs-read); margin: var(--g1) 0; }.acts { display: flex; gap: var(--g2); }.acts button { font-size: var(--fs-ui); padding: var(--space-hairline) var(--g3); }.original { font-size: var(--fs-ui); color: var(--dim); }.original .prose { font-size: var(--fs-body); color: var(--fg-muted); border-left: 2px solid var(--line-strong); padding-left: var(--g3); margin: var(--g0) 0 var(--g1); }
  @media (max-width: 650px) { .amend :global(textarea) { font-size: var(--fs-input); } }
  @media (max-width: 650px), (pointer: coarse) { .edit, .acts button, .message-menu summary { min-height: var(--tap); min-width: var(--tap); }.acts { gap: var(--g4); }.original summary { min-height: var(--tap); display: flex; align-items: center; gap: var(--g1); } }
</style>
