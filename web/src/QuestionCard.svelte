<script lang="ts">
  import DecisionSubject from './DecisionSubject.svelte';
  import { onMount, tick } from 'svelte';
  import { shiftConversation, syncConversationLayout } from './reading.ts';
  import DecisionInput from './DecisionInput.svelte';
  import { DecisionAnswer, decisionDock } from './decision-answer.svelte.ts';
  import TargetLinks from './TargetLinks.svelte';
  import Notice from './Notice.svelte';
  import { attachments, actorName, hasGrounds, type ImageRef, type Listing, type Question, type Submit, type Target } from './workspace.ts';
  // `answer` is given where this card is only read: the choices show, and answering opens the conversation.
  let { root, reading, data, question, send, disabled, visit, upload, loadImage, loadEvidence, answer: elsewhere }: { reading?: { id: string }; root: string; data: Listing; answer?: () => void; question: Question; send: Submit; disabled: boolean; visit: (target: Target) => void; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string>; loadEvidence: (id: string) => Promise<string> } = $props();
  const m = new DecisionAnswer(() => ({ question, data, send, disabled, upload }));
  const dock = decisionDock();
  const docked = $derived(!elsewhere && !!dock);
  $effect(() => {
    if (question.state !== 'yours' || elsewhere || !dock) return;
    dock.model = m;
    return () => { if (dock.model === m) dock.model = undefined; };
  });
  let lastQuestion: string | undefined;
  $effect(() => {
    if (lastQuestion !== undefined && question.id !== lastQuestion) m.problem = '';
    lastQuestion = question.id;
  });
  let card: HTMLElement;
  let options = $state<HTMLElement>();
  let pinned = $state(false);
  $effect(() => {
    if (!docked || dock?.model !== m || !m.keyboard) return;
    const frame = requestAnimationFrame(() => {
      const box = options?.closest('.pane-body');
      if (!options || !box) return;
      syncConversationLayout(box);
      const view = box.getBoundingClientRect(), row = options.getBoundingClientRect();
      if (row.height > view.height) return;
      const hidden = row.bottom > view.bottom ? row.bottom - view.bottom : Math.min(0, row.top - view.top);
      if (hidden) shiftConversation(box, Math.sign(hidden) * Math.ceil(Math.abs(hidden)));
      syncConversationLayout(box);
      pinned = row.height <= view.height / 2;
    });
    return () => { cancelAnimationFrame(frame); pinned = false; };
  });
  // A choice carries the written answer with it, so an answer waiting out of sight is shown before it is sent.
  function choose(option: string) {
    if (dock && dock.aside === m && (m.unsent || m.problem)) {
      dock.aside = undefined;
      m.problem ||= 'What you wrote here goes with your choice. Check it, then choose again.';
    } else void m.respondWithSelection(option);
  }
  const id = $derived(question.id);
  let showGrounds = $state(false);
  let evidence = $state('');
  let evidenceLoading = $state(false);
  let evidenceFailed = $state(false);
  const imageKey = $derived(`ac.answer.images.${data.actor}.${question.id}`);
  onMount(() => {
    m.answer = localStorage.getItem(`ac.answer.${question.id}`) ?? '';
    m.images = JSON.parse(localStorage.getItem(imageKey) ?? '[]');
    m.loaded = true;
  });
  $effect(() => {
    if (!m.loaded) return;
    if (m.images.length && !question.answer) localStorage.setItem(imageKey, JSON.stringify(m.images));
    else localStorage.removeItem(imageKey);
  });
  $effect(() => {
    if (reading?.id !== id) return;
    showGrounds = true;
    void tick().then(() => {
      const message = card?.closest('article');
      if (!message) return;
      message.tabIndex = -1;
      message.focus({ preventScroll: true });
      // This decision's input may just have resized the reader; settle that first, or it would restore the place left behind.
      const box = message.closest('.pane-body');
      if (box) syncConversationLayout(box);
      message.scrollIntoView({ block: 'start' });
    });
  });
  function fetchEvidence() { evidenceFailed = false; evidenceLoading = true; loadEvidence(question.id).then(page => { evidence = page; evidenceLoading = false; }).catch(() => { evidenceFailed = true; evidenceLoading = false; }); }
  $effect(() => { if (!showGrounds || !question.evidence_present || evidence || evidenceLoading || evidenceFailed) return; fetchEvidence(); });
  $effect(() => { if (m.loaded) localStorage.setItem(`ac.answer.${question.id}`, m.draft || m.answer); });
  const replacement = $derived(data.questions.find(q => q.id === question.superseded_by));
</script>
<section bind:this={card!} class="question board-card" data-state={question.state} aria-label="Decision in this conversation">
  {#if question.state === 'answered'}<p class="muted">Response recorded · this question is closed.</p>
    {#if question.recognition}
      <p class="prose">{actorName(data, question.recognition.actor)} recorded the commander's comment as <strong>{question.recognition.choice}</strong>.</p>
      {#if question.recognition.rationale}<p class="prose reason">{question.recognition.rationale}</p>{/if}
    {/if}
  {:else if question.state === 'withdrawn' && question.withdrawal}
    <Notice id="question-withdrawn" class="muted">Withdrawn by {actorName(data, question.withdrawal.actor)}</Notice>
    <p class="prose reason">{question.withdrawal.reason}</p>
  {:else if question.state === 'superseded'}
    <p class="muted">{replacement ? actorName(data, replacement.actor) : 'The asker'} replaced this decision{replacement?.thread === question.thread ? ' with a later question in this conversation' : ' in a later conversation'}.</p>
  {:else if question.state === 'stale'}<Notice id="question-stale" class="question-stale-line">This question's premise changed, so it must be asked again. Continue the conversation while main asks the new question.</Notice>{#if m.problem}<Notice id="question-problem" class="question-stale-line">{m.problem}</Notice>{/if}
  {:else if question.state === 'waiting'}<p class="muted">Waiting for {actorName(data, question.respondent)}.</p>
  {/if}
  <DecisionSubject {root} {data} {question} />
  {#if hasGrounds(question)}
    <button type="button" class="grounds-toggle" aria-expanded={showGrounds} onclick={() => showGrounds = !showGrounds}>{showGrounds ? 'Hide grounds' : 'Read grounds large'}</button>
    {#if showGrounds}
      <div class="grounds">
        {#if question.evidence_present}
          {#if evidence}<p class="muted">Static evidence page — scripts never run.</p><iframe class="evidence-frame" title="Decision evidence" sandbox="" loading="lazy" srcdoc={evidence}></iframe>
          {:else if evidenceLoading}<p class="muted">Loading evidence…</p>
          {:else if evidenceFailed}<Notice id="question-evidence-unavailable" class="muted">Evidence unavailable. <button type="button" onclick={fetchEvidence}>Retry</button></Notice>
          {:else}<p class="muted">Loading evidence…</p>{/if}
        {/if}
        {#if question.grounds_html}<div class="grounds-html">{@html question.grounds_html}</div>{/if}
        {#each question.images ?? [] as id}
          {#await loadImage(id)}<span class="muted">…</span>{:then url}<a href={url} target="_blank" rel="noreferrer"><img class="grounds-pic" src={url} alt="Decision grounds. Tap to enlarge." /></a>{:catch}<Notice id="image-unavailable-inline" tag="span" class="muted">Image unavailable</Notice>{/await}
        {/each}
      </div>
    {/if}
  {/if}
  {#if question.state === 'yours'}
    <p class="eyebrow">YOUR DECISION</p>
    {#if elsewhere}
    {#if m.answer || m.images.length}<Notice id="question-saved-answer" class="question-saved-answer">Your saved answer is waiting in the conversation.</Notice>{/if}
    <ul class="choices" aria-label="Choices">{#each question.options as option}<li>{option}</li>{/each}</ul>
    <button type="button" class="elsewhere" onclick={elsewhere}>Answer in the conversation ↗</button>
    {:else}
    <p class="muted">Answers close this decision. Main reviews comments. Notes keep it open.</p>
    <div class="options" class:pinned bind:this={options}>{#each question.options as option}<button disabled={m.disabled || m.uploading} onclick={() => choose(option)}>{option}</button>{/each}</div>
    {#if m.uploading && dock?.aside === m}<Notice id="composer-uploading" class="muted">The choices wait for the image on your answer: uploading {m.uploadIndex} of {m.uploadTotal}…</Notice>{/if}
    {#if !docked || (dock?.model && dock.model !== m)}<DecisionInput model={m} {loadImage} thread={false} />{/if}
    {/if}
  {/if}
  {#if question.affects.length}<p class="muted">One shared choice affects {question.affects.length} related {question.affects.length === 1 ? 'responsibility' : 'responsibilities'}.</p><TargetLinks {data} targets={question.affects} {visit} label="Affected responsibilities" />{/if}
</section>
<style>
  .reason { overflow-wrap: anywhere; white-space: pre-wrap; }
.question { border-left: 5px solid var(--dim); }.question[data-state="yours"] { border-left-color: var(--need); }.options { display: flex; flex-wrap: wrap; gap: var(--g3); margin: var(--g4) 0; }.options.pinned { position: sticky; bottom: 0; z-index: 1; background: var(--row); }.options button { text-align: left; font-size: var(--fs-body); padding: var(--g2) var(--g5); color: var(--fg); text-decoration: underline; box-shadow: inset 0 0 0 1px var(--fg); max-width: 100%; overflow-wrap: anywhere; }.eyebrow { margin: 0; font-size: var(--fs-ui); font-weight: 600; letter-spacing: .05em; color: var(--need); }.question :global(.question-stale-line) { font-size: var(--fs-ui); line-height: 1.6; color: var(--need); margin: 0; }
  .choices { margin: var(--g3) 0; padding-left: var(--g7); font-size: var(--fs-read); line-height: 1.6; overflow-wrap: anywhere; }
  .elsewhere { min-height: var(--tap); padding: var(--g2) var(--g5); font-weight: 600; box-shadow: inset 0 0 0 1px var(--fg); }
  :global(.question-saved-answer) { margin: var(--g1) 0 0; font-size: var(--fs-ui); color: var(--fg); }
  .grounds-toggle { margin-top: var(--g4); font-size: var(--fs-body); padding: var(--g2) var(--g5); color: var(--fg); text-decoration: underline; box-shadow: inset 0 0 0 1px var(--fg); }
  .grounds { margin-top: var(--g4); padding: var(--g5) var(--g7); background: var(--surface); border-left: 3px solid var(--line-strong); overflow-wrap: anywhere; font-size: var(--fs-read); line-height: 1.7; }
  .grounds-html :global(p) { margin: var(--g3) 0; }
  .grounds-html :global(table) { border-collapse: collapse; display: block; max-width: 100%; overflow-x: auto; }
  .grounds-html :global(td), .grounds-html :global(th) { border: 1px solid var(--line-strong); padding: var(--g1) var(--g3); }
  .grounds-html :global(pre) { max-width: 100%; overflow-x: auto; white-space: pre-wrap; }
  .evidence-frame { display: block; width: 100%; height: 70vh; border: 1px solid var(--line-strong); background: var(--surface); margin-bottom: var(--g4); }
  .grounds-pic { display: block; width: 100%; margin-top: var(--g4); }
  @media (max-width: 650px), (pointer: coarse) {
    .question.board-card { padding: var(--g2) 0 var(--g2) var(--g3); border-top: 0; border-right: 0; border-bottom: 0; border-left-width: 3px; border-radius: 0; }
    .grounds { margin-top: var(--g3); padding: var(--g2) 0; border-left: 0; background: transparent; }
    .grounds-html :global(blockquote) { margin: var(--g2) 0; border-inline-start: 2px solid var(--line-strong); padding-inline-start: var(--g7); }
    .grounds-html :global(ol), .grounds-html :global(ul) { padding-inline-start: var(--g6); margin-block: var(--g2); }
    .options button, .grounds-toggle { min-height: var(--tap); }
  }
</style>
