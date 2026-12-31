<script lang="ts">
  import type { readerLinks } from './readerLinks.ts';
  import Message from './Message.svelte';
  import AnswerInput from './AnswerInput.svelte';
  import QuestionCard from './QuestionCard.svelte';
  import MessageImage from './MessageImage.svelte';
  import LandingRecord from './LandingRecord.svelte';
  import Notice from '../shared/Notice.svelte';
  import { covers } from './boardScope.ts';
  import { actorName, digestOf, isLandingRecord, isSystemNote, messageOutcomes, outcomeText, outcomeSummary, type Comment, type ThreadsState, type Thread, type Target } from './threads.ts';
  import { pressed, type Outgoing, type Submit } from './outbox.ts';
  import { clock } from '../shared/basics.ts';
  import type { Snippet } from 'svelte';
  import type { Attachment } from 'svelte/attachments';
  import { amending } from './compose.generated.ts';
  
  let { report, reports = new Map(), root, links, repo, receipt, reading, data, thread, outgoing = [], arrived = () => {}, unseen, send, disabled, loadImage, loadEvidence, visit }: { report?: Snippet<[Comment]>; reports?: ReadonlyMap<string, unknown>; links?: ReturnType<typeof readerLinks>; repo?: string | null; receipt?: Snippet<[Comment, boolean?]>; reading?: { id: string }; root: string; data: ThreadsState; thread: Thread; outgoing?: Outgoing[]; arrived?: () => void; unseen?: (message: Comment) => Attachment | undefined; send: Submit; disabled: boolean; loadImage: (id: string) => Promise<string>; loadEvidence: (id: string) => Promise<string>; visit: (target: Target) => void } = $props();
  // A reply written on a report card shows on that card, not here: the same
  // words are drawn once.
  const comments = $derived(data.comments.filter(c => c.thread === thread.id && !c.report));
  const recorded = $derived(comments.map(value => ({ kind: 'message' as const, key: `message:${value.id}`, value })).sort((a, b) => a.value.recorded_at.localeCompare(b.value.recorded_at)));
  const settled = $derived(new Set((data.promises ?? []).filter(p => p.status === 'fulfilled').map(p => p.resolution)));
  const entries = $derived([...recorded.filter(entry => !settled.has(entry.value.id)), ...outgoing.map(value => ({ kind: 'outgoing' as const, key: `message:${value.id}`, value }))]);
  const seen = new Set<string>();
  let round = $state(0);
  const drawn = $derived.by(() => { void round; return entries.filter((entry, at) => (reading || at >= entries.length - 8 || seen.has(entry.key)) && seen.add(entry.key)); });
  const shown = $derived(new Set(entries.map(entry => entry.value.id))), here = (id: string | null) => shown.has(id ?? '');
  const noted = (entry: typeof entries[number]) => entry.kind === 'message' && isSystemNote(entry.value);
  const runs = $derived(drawn.reduce<(typeof entries)[]>((all, entry) => { const run = all.at(-1); if (run && noted(entry) && noted(run[0]!)) run.push(entry); else all.push([entry]); return all; }, []));
  $effect(() => { if (drawn.length < entries.length) requestAnimationFrame(() => setTimeout(() => { for (const { key } of entries) seen.add(key); round++; })); });
  let editing = $state('');
  let editingDigest = $state('');
  let editNotice = $state('');
  let revision = $state('');
  let editComposing = $state('');
  let editInput = $state<AnswerInput>();
  const editingMessage = $derived(data.comments.find(c => c.id === editing));
  const editChanged = $derived(!!editing && (!editingMessage || editingMessage.preview === true || !editingDigest || digestOf(editingMessage) !== editingDigest));
  function closeEdit() { editing = ''; editingDigest = ''; editNotice = ''; }

  const answers = (id: string) => data.questions.some(q => q.answer === id || q.recognition?.reviewed?.includes(id) || (q.id === id && q.recognition));
  const outcomeTextFor = (kind: string, reference: string) => outcomeText(data, kind, reference);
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
    if (outcome === 'unchanged' || (outcome === 'accepted' && await send({ operation: 'amend', thread: thread.id, comment: editing, body: revision, ...(data.comment_cursors ? { expected_digest: editingDigest } : {}) }))) closeEdit();
  }
  // Every save key saves this edit, and Escape leaves the edit and not the conversation.
  function keyed(e: KeyboardEvent, body: string) {
    if (e.key === 'Escape') { e.preventDefault(); closeEdit(); }
    else if (pressed(e) !== 'nothing') { e.preventDefault(); void amend(body); }
  }
  let known: Set<string> | undefined;
  $effect(() => {
    const keys = new Set(recorded.filter(e => !isSystemNote(e.value)).map(e => e.key));
    if (known && [...keys].some(key => !known!.has(key))) arrived();
    known = keys;
  });
</script>
{#snippet controls(message: Comment, borrowed = false)}
  <div class="meta">
    {#if !isLandingRecord(message)}<strong>{actorName(data, message.actor)}</strong><time datetime={message.recorded_at}>{clock(message.recorded_at)}</time>{#if message.amended}<span class="edited">Edited</span>{/if}{#if message.actor === 'commander'}<span class="outcome-badge" data-outcome={messageOutcomes(data, message.id).map(o => o.kind).join(' ') || 'none'}>{outcomeSummary(data, message.id)}</span>{/if}{/if}
    {#if message.actor === data.actor && editing !== message.id && !answers(message.id)}<button class="edit" disabled={message.preview === true} onclick={() => { editInput?.flush(); editing = message.id; editingDigest = digestOf(message); editNotice = ''; revision = message.body; }}>Edit</button>{/if}
    <details class="message-menu" class:record={isLandingRecord(message)}><summary aria-label="Message options">⋯</summary><div class="source">
      <strong>Source & delivery</strong><code>{message.id}</code>
      {#if borrowed}
        <p class="muted">Receipt unconfirmed for the displayed question.</p>
      {:else}
        <p class="muted">{message.actor === 'commander' ? (message.amended ? 'Edited human message' : 'Original human message') : `Agent-authored message by ${message.actor}`}{#if receipt}{' · '}{@render receipt(message, true)}{/if}</p>
        {#if message.amended}Displayed version{/if}<code>{digestOf(message)}</code>
        {#if message.amended}Original version<code>{message.source.snapshot}</code>{/if}
      {/if}
    </div></details>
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
{#snippet row(entry: typeof entries[number])}
    {#if entry.kind === 'message' && isLandingRecord(entry.value)}<LandingRecord {data} record={entry.value} load={loadImage} {controls} editing={editing === entry.value.id} />
    {:else if entry.kind === 'message' && reports.has(`ws-${entry.value.id}`)}<div data-entry={entry.key} {@attach unseen?.(entry.value)}>{@render report?.(entry.value)}</div>{:else}
    {@const question = entry.kind === 'message' ? data.questions.find(q => q.id === entry.value.id) : undefined}
    <article class="message" data-entry={entry.key} data-decision-target={question?.id} data-preview={entry.kind === 'message' && entry.value.preview === true ? 'true' : undefined} class:human={entry.kind === 'outgoing' || (entry.kind === 'message' && entry.value.actor === 'commander')}
      class:uncovered={entry.kind === 'message' && entry.value.mark === 'uncovered'}
      aria-label={entry.kind === 'outgoing' ? 'Outgoing message' : `Message from ${actorName(data, entry.value.actor)}`}>
    {#if entry.kind === 'message'}
    {@const message = entry.value}
    {@const borrowed = message.preview && !message.amended && !question?.body_preview ? question : undefined}
      {@render controls(message, !!borrowed)}
      {#if editing !== message.id}
      <div class="prose" {@attach borrowed ? undefined : unseen?.(message)}><Message text={borrowed?.body ?? message.body} {links} {data} {root} {repo} /></div>
      {/if}
      {#if !borrowed}{@render receipt?.(message)}{/if}
      {#if message.amended}<details class="original"><summary>Original · edited <time datetime={message.amended.at}>{clock(message.amended.at)}</time></summary><div class="prose"><Message text={message.amended.original} {links} {data} {root} {repo} /></div></details>{/if}
      {#each message.images ?? [] as image}<MessageImage {image} load={loadImage} />{/each}
      {#if message.actor === 'commander'}
        {@const linked = messageOutcomes(data, message.id)}
        {@const outcomes = linked.filter(o => o.kind !== 'answered' || o.reason || !here(o.reference))}
        {#if linked.length}{#if message.amended}<p class="outcome">These links reference the message; their applicability to the edited text is unverified.</p>{/if}{#each outcomes as outcome}<p class="outcome" data-outcome-detail={outcome.kind}>{#if outcome.kind !== 'answered' || !here(outcome.reference)}→ {outcomeTextFor(outcome.kind, outcome.reference)}<br />{/if}{#if outcome.reason}Reason: {outcome.reason}{/if}</p>{/each}{/if}
        {#each (data.promises ?? []).filter(p => p.source === message.id && !(p.status === 'fulfilled' && here(p.evidence) && p.source_digest === (message.amended?.digest ?? message.source.snapshot))) as promise (promise.id)}
          <p class="promise">{actorName(data, promise.actor)} · {promise.status === 'open' ? 'Open' : promise.status === 'fulfilled' ? 'Fulfilled' : 'Withdrawn'} · due {clock(promise.deadline)}{promise.status === 'open' && !promise.checkable ? ' · 확인 불가' : ''}{#if !here(promise.id)}<br />{promise.body}{/if}{#if promise.source_digest !== (message.amended?.digest ?? message.source.snapshot)}<br />Source message was edited after this promise.{/if}{#if promise.outcome_reference}<br />Outcome: {promise.outcome_kind} {promise.outcome_reference}{promise.outcome_phase ? ` (${promise.outcome_phase})` : ''}{promise.outcome_holds ? ' · 조건 충족' : ''}{/if}{#if promise.evidence}<br />Evidence: {promise.evidence}{/if}{#if promise.reason}<br />Reason: {promise.reason}{/if}</p>
        {/each}
      {/if}
      {#if question}<QuestionCard {root} {reading} {data} {question} {disabled} {visit} {loadImage} {loadEvidence} />{/if}
      {#if message.mark === 'uncovered'}<p class="unread">Not covered by the adopted knowledge</p>{:else if message.mark === 'recent'}<p class="unread">New since the last interpretation</p>{/if}
    {:else}
      {@const item = entry.value}
      <div class="meta"><strong>{actorName(data, data.actor)}</strong><Notice id="message-state" tag="span">{item.label}</Notice></div>
      <div class="prose"><Message text={item.command.body ?? ''} {links} {data} {root} {repo} /></div>
      {#each item.command.images ?? [] as id}
        {#await loadImage(id)}<span class="muted">Loading…</span>{:then url}<a href={url} target="_blank" rel="noreferrer"><img class="preview" src={url} alt="Attached to this message" /></a>{:catch}<Notice id="image-unavailable-inline" tag="span" class="muted">Image unavailable</Notice>{/await}
      {/each}
    {/if}
    </article>
    {/if}
{/snippet}
<section aria-label="Conversation" class="conversation">
  {#if covers(data, thread.id) && !outgoing.length && !data.comments.some(c => c.thread === thread.id)}<p class="muted">This space is ready for a conversation. The linked work shows above.</p>{/if}
  {#each runs as run (run[0]!.key)}
    {#if noted(run[0]!) && !(run.length === 1 && isLandingRecord(run[0]!.value as Comment))}<details class="notes"><summary>{run.length === 1 ? 'System note' : `${run.length} system notes`} · {clock((run.at(-1)!.value as Comment).recorded_at)}</summary>{#each run as entry (entry.key)}{@render row(entry)}{/each}</details>
    {:else}{@render row(run[0]!)}{/if}
  {/each}
</section>
<style>
  .preview { width: var(--width-thumb); height: 56px; object-fit: cover; margin: var(--g1); }
  .outcome { color: var(--fg-muted); font-size: var(--fs-ui); overflow-wrap: anywhere; margin: var(--g1) 0; }
  .outcome-badge { margin-left: auto; padding: 0 var(--g2); border-radius: var(--r-l); background: var(--row); font-size: var(--fs-meta); font-weight: 700; color: var(--fg); white-space: nowrap; }
  .outcome-badge[data-outcome='none'] { color: var(--dim); font-weight: 400; background: transparent; }
  .outcome-badge[data-outcome='declined'] { color: var(--need); background: var(--need-bg); }
  .promise { border-left: 2px solid var(--line-strong); padding-left: var(--g3); font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .notes { padding: var(--g2) 0; border-bottom: 1px solid var(--line); font-size: var(--fs-ui); color: var(--fg-muted); }.notes > summary { cursor: pointer; line-height: 1.5; }
  .message { margin: 0; padding: var(--g2) 0; border-bottom: 1px solid var(--line); }.human { border-left: 3px solid var(--fg-muted); padding-left: var(--g3); }.uncovered { border-left: 3px solid var(--line-strong); padding-left: var(--g3); }.meta { display: flex; justify-content: flex-start; align-items: baseline; flex-wrap: wrap; gap: var(--g4); font-size: var(--fs-ui); color: var(--fg-muted); }.human .meta { color: var(--fg); }time { order: -1; font-size: var(--fs-ui); color: var(--dim); font-variant-numeric: tabular-nums; }.prose { font-size: var(--fs-read); line-height: 1.5; margin: 0; overflow-wrap: anywhere; }.unread { color: var(--fg); text-decoration: underline; font-size: var(--fs-ui); margin: var(--g2) 0 0; }details { margin-top: 0; font-size: var(--fs-meta); color: var(--dim); }summary { cursor: pointer; }code { display: block; font-size: var(--fs-ui); overflow-wrap: anywhere; margin-top: var(--g2); }
  .message-menu { position: relative; margin-left: auto; }.message-menu summary { display: block; list-style: none; cursor: pointer; font-size: var(--fs-read); padding: 0 var(--g3); }.message-menu summary::-webkit-details-marker { display: none; }.message-menu > summary::before { content: none; }.source { position: absolute; right: 0; z-index: 5; width: var(--width-source); padding: var(--g4); background: var(--bg); border: 1px solid var(--line-strong); box-shadow: var(--popover-shadow); overflow-wrap: anywhere; }.source p { margin: var(--g2) 0; }
  .record .source { position: static; max-width: 100%; }.record summary { width: var(--tap); margin-left: auto; }
  .edited { color: var(--fg-muted); font-weight: 600; }.edit { background: none; color: var(--fg); text-decoration: underline; font-size: var(--fs-ui); padding: 0 var(--g1); }.amend :global(textarea) { min-height: 72px; font-size: var(--fs-read); margin: var(--g1) 0; }.acts { display: flex; gap: var(--g2); }.acts button { font-size: var(--fs-ui); padding: var(--space-hairline) var(--g3); }.original { font-size: var(--fs-ui); color: var(--dim); }.original .prose { font-size: var(--fs-body); color: var(--fg-muted); border-left: 2px solid var(--line-strong); padding-left: var(--g3); margin: var(--g0) 0 var(--g1); }
  @media (max-width: 650px), (pointer: coarse) { .notes > summary { min-height: var(--tap); display: flex; align-items: center; gap: var(--g1); }.meta { align-items: center; row-gap: 0; }.message-menu summary { display: grid; place-items: center; }.edit { margin-left: auto; }.edit + .message-menu { margin-left: 0; }.outcome-badge { order: 1; flex-basis: 100%; margin: 0; padding: 0; line-height: var(--g8); }.edit, .acts button, .message-menu summary { min-height: var(--tap); min-width: var(--tap); }.acts { gap: var(--g4); }.original summary { min-height: var(--tap); display: flex; align-items: center; gap: var(--g1); } }
</style>
