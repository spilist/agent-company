<script lang="ts">
  import { onMount, setContext, tick, untrack, type Snippet } from 'svelte';
  import { followConversation } from './reading.ts';
  import Conversation from './Conversation.svelte';
  import TerminalAction from './TerminalAction.svelte';
  import InputStatus from './InputStatus.svelte';
  import { messageDelivery } from './input-status.ts';
  import WikiPanel from './WikiPanel.svelte';
  import Delivery from './Delivery.svelte';
  import TargetLinks from './TargetLinks.svelte';
  import { keyboardDock } from './keyboard.svelte.ts';
  import Composer from './Composer.svelte';
  import DecisionInput from './DecisionInput.svelte';
  import { DecisionDock, type DecisionAnswer } from './decision-answer.svelte.ts';
  import MessageImage from './MessageImage.svelte';
  import LandingRecord from './LandingRecord.svelte';
  import Notice from './Notice.svelte';
  import LinkedText from './LinkedText.svelte';
  import { conversation } from './wikiLinks.ts';
  import { readerLinks } from './readerLinks.ts';
  import { productOfThread } from './products.ts';
  import { actorName, frameOf, fileLink, isLandingRecord, parentTitle, threadTitle, reviewLine, type Comment, type ImageRef, type Outbox, type SavedSubmission, type Submit, type Target, type Thread, type Workspace } from './workspace.ts';
  let { recovery, reading, refresh, data, available, observedSpeculatively, thread, connected, pending, busy, send, disabled, outbox, upload, download, loadImage, loadEvidence, close, open, visit, here, root, token }: { recovery?: Snippet; reading?: { id: string }; refresh: (speculative?: boolean) => Promise<void>; data: Workspace; available: boolean; observedSpeculatively: boolean; thread: Thread; connected: boolean; pending: SavedSubmission | null; busy: boolean; send: Submit; disabled: boolean; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; download: (id: string, title: string) => Promise<void>; loadImage: (id: string) => Promise<string>; loadEvidence: (id: string) => Promise<string>; close: () => void; open: (id: string) => void; visit: (target: Target) => void; here: string; root: string; token: string } = $props();
  const dock = keyboardDock();
  let mode = $state('conversation');
  const decision = setContext(DecisionDock, new DecisionDock(() => outbox, () => mode === 'conversation' && inUse()));
  let unsent = $state('');
  const asking = $derived(mode === 'conversation' ? decision.model ?? decision.closed : undefined);
  const answering = $derived(asking === decision.aside ? undefined : asking);
  const coarse = () => matchMedia('(pointer: coarse)').matches;
  const slot = (part: string) => pane?.querySelector<HTMLElement>(`:scope > .composer:not(.inactive)${part && ` ${part}`}`);
  function inUse() {
    const form = slot('');
    return !!form && (form.contains(document.activeElement) || form.contains(dock.current?.editor ?? null) || (!coarse() && form.matches(':hover')));
  }
  async function takeTurn() {
    if (answering && answering === decision.closed && !answering.unsent) decision.closed = undefined;
    else decision.aside = answering;
    await tick();
    slot(coarse() ? '.turn' : 'textarea.text')?.focus({ preventScroll: true });
  }
  let asked: DecisionAnswer | undefined;
  $effect.pre(() => {
    const next = asking;
    if (next === asked) return;
    asked = next;
    untrack(() => {
      if (next && !slot('')?.matches('[data-decision-composer]') && inUse()) decision.aside = next;
    });
  });
  $effect(() => {
    const held = decision.closed, area = pane;
    if (!held || !area) return;
    const settle = () => requestAnimationFrame(() => { if (decision.closed === held && !held.unsent && !inUse()) decision.closed = undefined; });
    if (!held.unsent) settle();
    area.addEventListener('focusout', settle);
    area.addEventListener('pointerout', settle);
    return () => { area.removeEventListener('focusout', settle); area.removeEventListener('pointerout', settle); };
  });
  let unconfirmed: SavedSubmission | null = null;
  $effect(() => {
    const now = pending, before = unconfirmed;
    unconfirmed = now && !now.committed ? now : null;
    if (now?.committed && before?.input.key === now.input.key && now.input.command.thread === thread.id)
      untrack(() => { for (const model of new Set([...decision.open, decision.closed])) model?.confirmed(now.input.command); });
  });
  const references = $derived(readerLinks(data, root));
  const repo = $derived(productOfThread(data, thread.id));
  let reader: ReturnType<typeof followConversation>;
  let live = $state(true);
  let unread = $state(false);
  const outgoing = $derived(outbox.outgoing.filter(item => item.command.thread === thread.id));
  function track(content: HTMLElement, target: typeof reading) {
    unread = false;
    reader = followConversation(content, following => {
      live = following;
      if (live) unread = false;
    }, !!target);
    return {
      update(next: typeof reading) { if (next) reader.readDecision(); else reader.jump(); },
      destroy: reader.destroy,
    };
  }
  let opened = $state(false), firstOpen = true, marked = '';
  async function markSeen(force = false) {
    if (!opened || !available || mode !== 'conversation' || document.hidden || data.actor !== 'commander' || !thread.finished || thread.done) return;
    const key = `${thread.coverage.digest}:${thread.fold_revision ?? 0}`;
    if (marked === key) return;
    if (!force) {
      const latest = data.comments.filter(c => c.thread === thread.id && !c.report && !isLandingRecord(c)).at(-1);
      if (!latest || latest.actor === data.actor) return;
    }
    marked = key;
    const speculative = observedSpeculatively;
    try {
      const response = await fetch(`${root.replace(/\/$/, '')}/api/conversation-fold`, {
        method: 'PUT', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
        body: JSON.stringify({ thread: thread.id, digest: thread.coverage.digest, revision: thread.fold_revision ?? 0 }),
        signal: AbortSignal.timeout(15000)
      });
      if (response.ok) await refresh(speculative);
      else if (response.status === 409) marked = '';
    } catch { marked = ''; }
  }
  function acknowledge() {
    if (!opened || !available || filling || mode !== 'conversation' || document.hidden) return;
    void markSeen(firstOpen);
    firstOpen = false;
  }
  $effect(() => {
    if (!opened) return;
    const visibleReady = mode === 'conversation' && available && !document.hidden && !filling;
    const active = visibleReady && data.actor === 'commander' && thread.finished && !thread.done;
    const digest = thread.coverage.digest, revision = thread.fold_revision ?? 0;
    if (!visibleReady || digest === undefined || revision === undefined) return;
    if (active) acknowledge(); else firstOpen = false;
  });
  const filling = $derived((data.screen_pending === true && (data.pending_thread ?? thread.id) === thread.id) || data.comments.some(c => c.thread === thread.id && c.preview === true));
  let loaded = $state(false);
  let heading: HTMLHeadingElement;
  let pane = $state<HTMLElement>();
  const hasDelivery = $derived(data.delivery.attempts.some(a => a.thread === thread.id) || data.delivery.pending.some(p => p.thread === thread.id));
  const latest = $derived(data.comments.findLast(c => c.thread === thread.id && c.actor === 'commander'));
  const local = $derived(pending?.actor === data.actor && pending.input.command.operation === 'comment' && pending.input.command.thread === thread.id);
  const frame = $derived(frameOf(data, thread));
  const current = $derived(thread.interpretation?.current);
  const links = $derived(data.interpretations.filter(i => i.thread === thread.id || i.object === (thread.target.kind === 'main' || thread.target.kind === 'document' ? '' : thread.target.id)));
  const tasks = $derived(data.journal.tasks.filter(t => (thread.target.kind === 'task' && thread.target.id === t.id) || (thread.target.kind === 'mission' && thread.target.id === t.mission) || links.some(i => i.object === t.id)));
  const clock = (at: string) => new Date(at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  // A report's preview follows from that report alone: no commit means no preview, a commit
  // that cannot be reached through the file screen fails visibly, and a reachable commit
  // opens its own preview. It never borrows another commit's preview.
  const preview = (commit: string | null) => !commit ? { kind: 'none' as const } : !data.files ? { kind: 'failed' as const } : { kind: 'ready' as const, url: `${data.files}?commit=${encodeURIComponent(commit)}` };
  onMount(() => { mode = new URLSearchParams(location.search).has('conversation') ? 'conversation' : localStorage.getItem(`ac.thread.mode.${thread.id}`) ?? 'conversation'; loaded = true;
    // Opening a conversation is ready to type on a keyboard device; on a touch screen focusing the input would raise the keyboard unasked, so the title takes focus there.
    if (coarse()) heading.focus({ preventScroll: true });
    else void tick().then(() => { if (!pane?.contains(document.activeElement)) (slot('textarea.text') ?? heading)?.focus({ preventScroll: true }); });
    opened = true;
    const wake = () => acknowledge();
    document.addEventListener('visibilitychange', wake);
    return () => document.removeEventListener('visibilitychange', wake);
  });
  $effect(() => { if (reading) mode = 'conversation'; });
  $effect(() => { if (loaded) localStorage.setItem(`ac.thread.mode.${thread.id}`, mode); });
</script>

{#snippet wholeTask(id: string, what: string)}{@const whole = conversation(data, root, id)}{#if whole && id !== thread.id}<p class="muted">Shortened here. <a href={whole.href} onclick={e => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); open(id); }}>Read the whole {what} ↗</a></p>{/if}{/snippet}{#snippet referenceLink(text: string, repository: string | null | undefined)}
  {#if !text.startsWith('/') && references.prose(text, repository).some(part => part.link)}
    <code><LinkedText {text} links={references} {data} {root} repo={repository} /></code>
  {:else if fileLink(data, text, here)}
    <a href={fileLink(data, text, here)}>{text}</a>
  {:else}<code>{text}</code>{/if}
{/snippet}

{#snippet receipt(message: Comment)}
  {#if message.actor === 'commander'}
    <Notice id="message-delivery" class="receipt" aria-label={!local && message.id === latest?.id ? 'Latest input delivery' : 'Message delivery'}>{messageDelivery(data, thread, message)}{connected ? '' : ' · last observation'}</Notice>
  {/if}
{/snippet}
{#snippet turn()}
  {#if !dock.current}<button type="button" class="turn" onclick={() => void takeTurn()}>{answering ? (unsent ? `Message · ${unsent}` : 'Write a message') : asking === decision.closed ? 'What you wrote for the closed decision' : asking?.waits ? `Answer the decision · ${asking.waits}` : 'Answer the decision'}</button>{/if}
{/snippet}
<aside class="pane" aria-label="Selected conversation" bind:this={pane!}>
  <header class="owner"><p class="parent">{thread.target.kind === 'mission' ? 'GOAL' : thread.target.kind.toUpperCase()} / {parentTitle(data, thread.target)}</p>
    <TerminalAction {data} {thread} {here} />
    <div class="head-actions"><button class="close" aria-label="Close conversation" onclick={close}>×</button></div></header>
  <h2 bind:this={heading!} tabindex="-1">{threadTitle(data, thread)}</h2>
  <nav aria-label="Conversation views">{#each [['conversation','Conversation'],['knowledge','Knowledge']] as [key,label]}<button class:active={mode === key} aria-pressed={mode === key} onclick={() => mode = key}>{label}</button>{/each}</nav>
  <div class="reader">
  <div class="pane-body" aria-busy={filling}>
    {#if mode === 'conversation'}
      <div use:track={reading}>
      {#each tasks as one (one.id)}
        {@const taskRepo = data.goals.flatMap(g => g.work).find(w => w.task === one.id)?.repository ?? repo}
        <section class="reports" aria-label="Work reports"><p class="work-head">Work · {data.goals.flatMap(g => g.work).find(w => w.task === one.id)?.label}</p>
          {#if !one.reports.length}<p class="muted">No report yet.</p>{/if}
          {#each [...one.reports].reverse() as card (card.id)}
            {@const state = preview(card.commit)}
            {@const latest = one.reports.find(r => r.id === one.latest_report) ?? one.reports.at(-1)}
            <article class="report-card" aria-label={`Report: ${card.id}`} data-reference-scope={card.id}>
              <p class="eyebrow">{card.outcome === 'uncertain' ? 'Uncertain outcome' : card.outcome === 'waiting' ? 'Waiting condition' : 'Report'}{#if card.id === latest?.id} · latest{/if} · {clock(card.recorded_at)} · {actorName(data, card.actor)}</p>
              <p class="prose"><LinkedText text={card.summary} links={references} {data} {root} repo={taskRepo} /></p>
              {#if card.cut}{@render wholeTask(one.id, 'report')}{/if}
              {#if card.gate}<p class="gate" class:fail={card.gate.status === 'fail'}>gate: {card.gate.status} — {card.gate.observation}</p>{/if}
              {#if card.resume_when}<p>Resume when: {card.resume_when}</p>{/if}
              {#each card.evidence as evidence}<p class="evidence">{evidence.observation}<br />{@render referenceLink(evidence.reference, taskRepo)}</p>{/each}
              {#if card.commit}<p class="commit">Commit <code>{card.commit.slice(0, 7)}</code></p>{/if}
              <p class="review-status">{reviewLine(data, card)}</p>
              {#if state.kind === 'ready'}<p class="preview"><a href={state.url}>Open preview</a></p>
              {:else if state.kind === 'failed'}<Notice id="thread-preview-failed" class="thread-preview-failed">Preview failed</Notice>
              {:else}<p class="preview">No preview</p>{/if}
              {#each data.comments.filter(c => c.thread === thread.id && c.report === card.id) as reply (reply.id)}
                {#if isLandingRecord(reply)}<LandingRecord {data} record={reply} load={loadImage} />{:else}
                <p class="reply" data-reference-scope={reply.id}><strong>{actorName(data, reply.actor)}</strong> · {clock(reply.recorded_at)}{#if reply.amended} · Edited{/if}<br /><LinkedText text={reply.body} links={references} {data} {root} repo={taskRepo} />{#each reply.images ?? [] as image}<MessageImage {image} load={loadImage} />{/each}</p>
                {@render receipt(reply)}{/if}
              {/each}
              <Composer context={`thread.${thread.id}.report.${card.id}`} thread={thread.id} target={thread.target} {outbox} {upload} {loadImage} label={`Reply on report ${card.id}`} placeholder="Reply on this report…" report={card.id} sendLabel="Send reply" />
            </article>
          {/each}
          {#each one.assessments.slice(-1) as assessment}<p class="assessment"><strong>{assessment.consumer === 'commander' ? 'Human assessment' : 'Technical assessment'} · {actorName(data, assessment.consumer)}</strong> {assessment.verdict} · {assessment.summary}</p>{#if assessment.cut}{@render wholeTask(one.id, 'assessment')}{/if}
            {#each assessment.evidence ?? [] as record}
              {#if record.reference.startsWith('ac:product:')}<p class="evidence">{record.observation}<br /><code>{record.reference}</code></p>{/if}
            {/each}
          {/each}</section>
      {/each}
      {#if thread.target.kind === 'document'}<p class="work-line">Document · {@render referenceLink(thread.target.reference, repo)} · version {thread.target.version}</p>{/if}
      {#if frame}<div class="interpretation" class:earlier={!current}><p class="eyebrow">{current ? 'CURRENT INTERPRETATION' : 'EARLIER INTERPRETATION · NEW CONTEXT'}</p><p>{frame.summary}</p><p class="next">Next: {frame.next}</p>{#if frame.links.length}<TargetLinks {data} targets={frame.links} {visit} label="Related context" />{/if}</div>{/if}
      <details class="work-line" class:empty={!hasDelivery}><summary>Delivery</summary>{#if hasDelivery}<Delivery {data} {thread} />{/if}</details>
      <Conversation {root} links={references} {repo} {receipt} {reading} {data} {thread} {outgoing} arrived={() => unread = !live} {send} {disabled} {upload} {loadImage} {loadEvidence} {visit} />
      {#if local}<InputStatus {data} {thread} {connected} {pending} {busy} />{/if}
      </div>
    {:else if mode === 'knowledge'}<WikiPanel {root} {token} {data} {thread} {disabled} {download} {send} {open} />
    {/if}
  </div>
  {#if mode === 'conversation' && !live && (unread || outgoing.length)}
    <div class="jump"><Notice id="thread-jump" tag="span"><button onclick={() => reader.jump()}>{outgoing.at(-1)?.label ?? 'New messages'} ↓</button></Notice></div>
  {:else if mode === 'conversation' && filling}
    <div class="jump filling"><Notice id="thread-filling" tag="span">Loading the rest of this conversation…</Notice></div>
  {/if}
  </div>
  {#each answering ? [answering] : [] as model (model)}{#if recovery}<div class="decision-recovery">{@render recovery()}</div>{/if}<DecisionInput {model} {loadImage} {turn} written={() => void takeTurn()} />{/each}
  <Composer grouped active={!answering} recovery={answering ? undefined : recovery} turn={asking && !answering ? turn : undefined} bind:unsent context={`thread.${thread.id}`} thread={thread.id} target={thread.target} {outbox} {upload} {loadImage} label="Message" placeholder="Continue this conversation…" />
  {#if dock.host === 'pane' && dock.current}<div class="keyboard">{@render dock.current.keys()}</div>{/if}
</aside>
<style>
  :global(.receipt) { color: var(--fg-muted); font-size: var(--fs-ui); line-height: 1.4; overflow-wrap: anywhere; margin: var(--g1) 0; }
  .work-line.empty { visibility: hidden; }
  .work-line { margin: 0 0 var(--g4); font-size: var(--fs-ui); }.work-line summary { cursor: pointer; font-weight: 700; }
  .reports { margin: 0 0 var(--g4); }.work-head { margin: 0 0 var(--g3); font-size: var(--fs-ui); font-weight: 700; }
  .report-card { border: 1px solid var(--line-strong); background: var(--row); padding: var(--g4); margin: 0 0 var(--g4); }
  .report-card .eyebrow { font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); margin: 0 0 var(--g2); }
  .report-card .prose { font-size: var(--fs-body); margin: 0 0 var(--g2); }.report-card .evidence { font-size: var(--fs-ui); line-height: 1.5; overflow-wrap: anywhere; margin: var(--g1) 0; }
  .report-card .gate { font-size: var(--fs-ui); margin: var(--g1) 0; }.report-card .gate.fail { color: var(--need); font-weight: 700; }
  .report-card .commit { font-size: var(--fs-ui); color: var(--fg-muted); margin: var(--g1) 0; }
  .report-card .preview { font-size: var(--fs-ui); margin: var(--g2) 0; }.report-card .preview a { text-decoration: underline; }.report-card :global(.thread-preview-failed) { font-size: var(--fs-ui); font-weight: 600; margin: var(--g2) 0; color: var(--need); }
  .report-card .reply { border-top: 1px solid var(--line); padding-top: var(--g2); margin: var(--g2) 0; font-size: var(--fs-ui); line-height: 1.5; overflow-wrap: anywhere; }
  .report-card :global(.composer) { margin-top: var(--g3); }
  .pane { position: absolute; inset: 0 0 0 auto; width: var(--width-pane); max-width: 100vw; min-width: 0; z-index: 20; background: var(--bg); border-left: 1px solid var(--line-strong); display: flex; flex-direction: column; color: var(--fg); }
  header { padding: var(--g1) var(--g5) 0; display: grid; grid-template-columns: minmax(0, 1fr) auto auto; align-items: center; gap: var(--g1); }
  .parent { margin: 0; font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }.head-actions { grid-column: 3; grid-row: 1; display: flex; align-items: center; gap: var(--g0); }.close { background: none; font-size: var(--fs-title); padding: 0 var(--g2); }
  h2 { font-size: var(--fs-read); font-weight: 700; line-height: 1.4; margin: var(--g0) var(--g5); overflow-wrap: anywhere; }
  nav { display: flex; margin: 0; padding: 0; border-bottom: 1px solid var(--line); }nav button { background: none; border-radius: 0; padding: 0 var(--g6); min-height: var(--tap); font-size: var(--fs-body); color: var(--dim); border-bottom: 2px solid transparent; }nav button.active { color: var(--fg); font-weight: 700; border-bottom-color: var(--fg); }
  .decision-recovery { padding: 0 var(--g5); }
  .turn { justify-self: start; min-height: var(--tap); padding: 0 var(--g2); background: transparent; color: var(--fg-muted); font-size: var(--fs-ui); text-decoration: underline; }
  .reader { position: relative; flex: 1; min-height: 30px; }
  .jump.filling { pointer-events: none; color: var(--dim); font-size: var(--fs-meta); }
  .jump { position: absolute; bottom: 6px; right: 12px; z-index: 2; }
  .jump button { min-height: var(--tap); background: var(--fg); color: var(--bg); padding: 0 var(--g5); }
  .pane-body { height: 100%; min-width: 0; padding: var(--g3) var(--g5); overflow-x: hidden; overflow-y: auto; overflow-wrap: anywhere; overflow-anchor: none; overscroll-behavior: contain; scroll-padding-block: var(--g1); }.pane > :global(.composer) { flex-shrink: 1; min-height: 60px; background: var(--bg); padding-bottom: var(--space-dock); }.interpretation { border-left: 3px solid var(--line-strong); padding: var(--g2) var(--g4); margin-bottom: var(--g6); font-size: var(--fs-body); line-height: 1.5; background: var(--row); }.interpretation p { margin: var(--g1) 0; }.interpretation.earlier { border-color: var(--need); background: var(--need-bg); }.eyebrow { font-size: var(--fs-tag); letter-spacing: .05em; color: var(--dim); }.earlier .eyebrow { color: var(--need); }.next { color: var(--fg-muted); }
  details { font-size: var(--fs-ui); margin: var(--g4) 0; }summary { cursor: pointer; line-height: 1.5; }.prose { font-size: var(--fs-body); }code { font-size: var(--fs-ui); overflow-wrap: anywhere; }.assessment { padding: var(--g3); background: var(--row); font-size: var(--fs-ui); margin-top: var(--g4); }.evidence { line-height: 1.5; overflow-wrap: anywhere; }.review-status { font-size: var(--fs-ui); line-height: 1.5; overflow-wrap: anywhere; margin: var(--g2) 0; color: var(--fg-muted); }
  @media (max-width: 650px) { .pane-body { padding: var(--g4) var(--g4); } .pane-body :global(.report-card), .pane-body :global(.interpretation) { margin-left: 0; margin-right: 0; padding-inline: var(--g3); } header { padding: var(--space-top) var(--g5) 0; }h2 { margin: var(--g1) var(--g5); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }nav button { padding: 0 var(--g4); font-size: var(--fs-ui); } }
  @media (max-width: 650px), (pointer: coarse) { .close, .head-actions button { min-width: var(--tap); min-height: var(--tap); } }
  @media (max-width: 899px) {
    .pane { width: 100%; }
    header { padding-top: var(--space-top); }
    .pane:has(.pane-body :global(.keyboard-open)) > :global(.composer:not(:has(.recovery))) { display: none; }
    .pane:has(.pane-body :global(.keyboard-open)) > :global(.composer > :not(.recovery)) { display: none; }
    .pane:has(> :global(.composer.keyboard-open)) .reader { min-height: min(120px, calc(var(--app-height, 100dvh) * .125)); }
    .pane:has(:global(.keyboard-open)) h2 { flex: none; }
    .pane > :global(.composer.keyboard-open) { overflow-y: auto; }
  }
  @media (max-width: 650px) { :global(.withPanel) header { padding-top: var(--g1); } }
  @media (max-width: 650px) and (max-height: 740px) {
    :global(.withPanel) .pane:has(:global(.keyboard-open)) h2 { display: none; }
  }
  @media (max-width: 899px) and (max-height: 500px) {
    .pane:has(> :global(.composer.keyboard-open)) .reader { min-height: 30px; }
    .pane:has(:global(.keyboard-open)) :is(h2, nav) { display: none; }
  }
  @media (min-width: 1200px) { .pane { position: static; width: var(--width-split); max-width: none; height: 100%; min-height: 0; z-index: auto; } }
</style>
