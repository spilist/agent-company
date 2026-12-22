<script lang="ts">
  import DecisionSubject from './DecisionSubject.svelte';
  import { tick } from 'svelte';
  import { shiftConversation, syncConversationLayout } from './reading.ts';
  import { answerTarget } from './answer-target.svelte.ts';
  import { answerKey, readable, uploads } from './drafts.svelte.ts';
  import { SteadyChoices } from './steady.svelte.ts';
  import TargetLinks from './TargetLinks.svelte';
  import Notice from './Notice.svelte';
  import { actorName, hasGrounds, type Listing, type Question, type Target } from './workspace.ts';
  let { root, reading, data, question, disabled, visit, loadImage, loadEvidence, choose, answer: elsewhere }: { reading?: { id: string }; root: string; data: Listing; answer?: () => void; choose?: (option: string) => Promise<boolean>; question: Question; disabled: boolean; visit: (target: Target) => void; loadImage: (id: string) => Promise<string>; loadEvidence: (id: string) => Promise<string> } = $props();
  const answers = answerTarget();
  let problem = $state(''), looked = $state(0);
  const id = $derived(question.id), choices = new SteadyChoices(() => id);
  $effect(() => { void id; void disabled; choices.restart(); });
  $effect(() => { if (answers?.settling) choices.restart(); });
  let card: HTMLElement;
  let options = $state<HTMLElement>();
  let pinned = $state(false);
  const typing = $derived(!!answers?.typing && answers.id === question.id);
  $effect(() => {
    if (!typing) return;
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
  let showGrounds = $state(false);
  let evidence = $state('');
  let evidenceLoading = $state(false);
  let evidenceFailed = $state(false);
  const adding = $derived(uploads.get(answerKey(question.id)));
  const saved = () => { const kept = readable(answerKey(question.id), data.actor); return !kept || kept.body || kept.images.length || kept.lost; };
  $effect(() => {
    if (reading?.id !== id) return;
    showGrounds = true;
    void tick().then(() => {
      const message = card?.closest('article');
      if (!message) return;
      message.tabIndex = -1;
      message.focus({ preventScroll: true });
      const box = message.closest('.pane-body');
      if (box) syncConversationLayout(box);
      message.scrollIntoView({ block: 'start' });
    });
  });
  let table = $state(''), tableFailed = $state(false);
  function fetchTable() { if (table) return; tableFailed = false; loadEvidence(`${question.id}/table`).then(html => { table = html; }).catch(() => { tableFailed = true; }); }
  function fetchEvidence() { evidenceFailed = false; evidenceLoading = true; loadEvidence(question.id).then(page => { evidence = page; evidenceLoading = false; }).catch(() => { evidenceFailed = true; evidenceLoading = false; }); }
  $effect(() => { if (!showGrounds || !question.evidence_present || evidence || evidenceLoading || evidenceFailed) return; fetchEvidence(); });
  const kept = $derived.by(() => { void looked; return !!adding || saved(); });
  async function pick(option: string) {
    looked++; if (kept) return;
    problem = '';
    if (!await choose!(option)) { problem = 'This answer is not confirmed. The notice above says why.'; }
  }
  const replacement = $derived(data.questions.find(q => q.id === question.superseded_by));
</script>
{#snippet offered(off: boolean, take: (option: string) => void)}
  <div class="offered" class:pinned bind:this={options} {@attach choices.watch}>
    <Notice id="question-early-press" class="question-early-press">{choices.early ? 'The page just moved. Choose again.' : ''}</Notice>
    <div class="options" role="group" aria-label="Choices">{#each question.options as option}<button type="button" disabled={off} onfocus={() => choices.focus(option)} onkeydown={e => choices.key(e)} onpointerdown={() => choices.down(option)} onpointercancel={() => choices.cancel()} onclick={() => { if (choices.chosen(option)) take(option); }}>{option}</button>{/each}</div>
  </div>
{/snippet}
<section bind:this={card!} class="question" class:board-card={!elsewhere} class:inplace={!!elsewhere} data-state={question.state} aria-label="Decision in this conversation">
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
  {:else if question.state === 'stale'}<Notice id="question-stale" class="question-stale-line">This question's premise changed, so it must be asked again. Continue the conversation while main asks the new question.</Notice>
  {:else if question.state === 'waiting'}<p class="muted">Waiting for {actorName(data, question.respondent)}.</p>
  {/if}
  <DecisionSubject {root} {data} {question} />
  {#if question.rule_changes_html}<section class="rule-changes" aria-label="Changed rule rows">{#if question.rule_changes_html.includes('<table')}<h3>Rule changes reported by the worker</h3>{/if}<div class="rule-changes-html">{@html question.rule_changes_html}{#if question.rule_table}<details ontoggle={event => { if (event.currentTarget.open) fetchTable(); }}><summary>Whole table</summary>{#if tableFailed}<Notice id="question-evidence-unavailable" class="muted">Evidence unavailable. <button type="button" onclick={fetchTable}>Retry</button></Notice>{:else}{@html table}{/if}</details>{/if}</div></section>{/if}
  {#if hasGrounds(question)}
    {#if !elsewhere}<button type="button" class="grounds-toggle" aria-expanded={showGrounds} onclick={() => showGrounds = !showGrounds}>{showGrounds ? 'Hide grounds' : 'Read grounds large'}</button>{/if}
    {#if showGrounds || elsewhere}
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
    {#if elsewhere}
    {#if kept}<Notice id="question-saved-answer" class="question-saved-answer">Your saved answer is waiting in the conversation.</Notice>{/if}
    {#if choose && !kept}{@render offered(disabled, option => void pick(option))}
    {:else}<ul class="choices" aria-label="Choices">{#each question.options as option}<li>{option}</li>{/each}</ul>{/if}
    {#if problem}<Notice id="question-problem" class="question-stale-line">{problem}</Notice>{/if}
    <button type="button" class="elsewhere" onclick={elsewhere}>Answer in the conversation ↗</button>
    {:else}
    {@render offered(disabled || !!adding?.total, option => void answers?.answer(option, question))}
    <p class="muted">Answers close this decision. Main reviews comments. Notes keep it open.</p>
    {#if adding?.total && answers?.id !== question.id}<Notice id="composer-uploading" class="muted">The choices wait for the image on your answer: uploading {adding.index} of {adding.total}…</Notice>{/if}
    {/if}
  {/if}
  {#if question.affects.length}<p class="muted">One shared choice affects {question.affects.length} related {question.affects.length === 1 ? 'responsibility' : 'responsibilities'}.</p><TargetLinks {data} targets={question.affects} {visit} label="Affected responsibilities" />{/if}
</section>
<style>
  .reason { overflow-wrap: anywhere; white-space: pre-wrap; }
.question { border-left: 5px solid var(--dim); }.question[data-state="yours"] { border-left-color: var(--need); }.options { display: flex; flex-wrap: wrap; gap: var(--g3); margin: var(--g4) 0; }.offered { position: relative; }.offered.pinned { position: sticky; bottom: 0; z-index: 1; background: var(--row); }.offered :global(.question-early-press) { position: absolute; bottom: 100%; left: 0; z-index: 2; margin: 0; padding: var(--g2) var(--g3); background: var(--fg); color: var(--bg); font-size: var(--fs-ui); }.offered :global(.question-early-press:empty) { padding: 0; }.options button { text-align: left; font-size: var(--fs-body); padding: var(--g2) var(--g5); color: var(--fg); text-decoration: underline; box-shadow: inset 0 0 0 1px var(--fg); max-width: 100%; overflow-wrap: anywhere; }.question :global(.question-stale-line) { font-size: var(--fs-ui); line-height: 1.6; color: var(--need); margin: 0; }
  .choices { margin: var(--g3) 0; padding-left: var(--g7); font-size: var(--fs-read); line-height: 1.6; overflow-wrap: anywhere; }
  .question.inplace { padding: 0; border: 0; min-width: 0; }.inplace .grounds { margin-top: 0; }.inplace .offered { position: sticky; bottom: var(--request-height, 0px); z-index: 1; background: var(--row); border-top: 1px solid var(--line); }.inplace .options { max-height: 45vh; overflow-y: auto; margin: 0; padding: var(--g3) 0; }
  .elsewhere { min-height: var(--tap); padding: var(--g2) var(--g5); font-weight: 600; box-shadow: inset 0 0 0 1px var(--fg); }
  :global(.question-saved-answer) { margin: var(--g1) 0 0; font-size: var(--fs-ui); color: var(--fg); }
  .grounds-toggle { margin-top: var(--g4); font-size: var(--fs-body); padding: var(--g2) var(--g5); color: var(--fg); text-decoration: underline; box-shadow: inset 0 0 0 1px var(--fg); }
  .grounds { margin-top: var(--g4); padding: var(--g5) var(--g7); background: var(--surface); border-left: 3px solid var(--line-strong); overflow-wrap: anywhere; font-size: var(--fs-read); line-height: 1.7; }
  .grounds-html :global(p) { margin: var(--g3) 0; }
  .grounds-html :global(table) { border-collapse: collapse; display: block; max-width: 100%; overflow-x: auto; }
  .grounds-html :global(td), .grounds-html :global(th) { border: 1px solid var(--line-strong); padding: var(--g1) var(--g3); }
  .grounds-html :global(pre) { max-width: 100%; overflow-x: auto; white-space: pre-wrap; }
  .rule-changes { margin-block: var(--g3); overflow-wrap: anywhere; }
  .rule-changes-html :global(strong) { background: var(--row); }
  .rule-changes h3 { margin: 0 0 var(--g3); font-size: var(--fs-body); }
  .rule-changes-html { max-width: 100%; min-width: 0; }
  .rule-changes-html :global(p) { margin: var(--g2) 0 0; font-size: var(--fs-ui); line-height: 1.35; }
  .rule-changes-html :global(table) { width: 100%; border-collapse: collapse; table-layout: fixed; font-size: var(--fs-ui); line-height: 1.35; }
  .rule-changes-html :global(th), .rule-changes-html :global(td) { border: 1px solid var(--line-strong); padding: var(--g1) var(--g2); text-align: left; vertical-align: top; white-space: normal; overflow-wrap: anywhere; word-break: break-word; }
  .rule-changes-html :global(th):first-child, .rule-changes-html :global(td):first-child { width: var(--width-rule-name); }
  .rule-changes-html :global(th):nth-child(2), .rule-changes-html :global(td):nth-child(2) { width: var(--width-rule-case); }
  .rule-changes-html :global(th):nth-child(3), .rule-changes-html :global(td):nth-child(3),
  .rule-changes-html :global(th):nth-child(4), .rule-changes-html :global(td):nth-child(4) { width: var(--width-rule-name); }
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
