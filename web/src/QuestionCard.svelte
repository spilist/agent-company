<script lang="ts">
  import DecisionSubject from './DecisionSubject.svelte';
  import { onMount, tick } from 'svelte';
  import AnswerInput from './AnswerInput.svelte';
  import TargetLinks from './TargetLinks.svelte';
  import Notice from './Notice.svelte';
  import { attachments, actorName, hasGrounds, type ImageRef, type Listing, type Question, type Submit, type Target } from './workspace.ts';
  // `answer` is given where this card is only read: the choices show, and answering opens the conversation.
  let { root, reading, data, question, send, disabled, visit, upload, loadImage, loadEvidence, answer: elsewhere }: { reading?: { id: string }; root: string; data: Listing; answer?: () => void; question: Question; send: Submit; disabled: boolean; visit: (target: Target) => void; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string>; loadEvidence: (id: string) => Promise<string> } = $props();
  let answer = $state('');
  let composing = $state('');
  let draft = $state('');
  let answerInput = $state<AnswerInput>();
  let images = $state<ImageRef[]>([]);
  let uploading = $state(false);
  let uploadTotal = $state(0), uploadIndex = $state(0);
  let problem = $state('');
  let lastQuestion: string | undefined;
  $effect(() => {
    if (lastQuestion !== undefined && question.id !== lastQuestion) { problem = ''; revealHere = null; recoveriesHere = 0; secretValue = null; revealError = ''; revealing = false; }
    lastQuestion = question.id;
  });
  let input = $state<HTMLInputElement>();
  let loaded = $state(false);
  let card: HTMLElement;
  const id = $derived(question.id);
  let showGrounds = $state(false);
  let evidence = $state('');
  let evidenceLoading = $state(false);
  let evidenceFailed = $state(false);
  let secretValue = $state<string | null>(null);
  let revealHere = $state<'none' | 'issued' | 'shown' | null>(null);
  let recoveriesHere = $state(0);
  let revealError = $state('');
  let revealing = $state(false);
  const imageKey = $derived(`ac.answer.images.${data.actor}.${question.id}`);
  onMount(() => {
    answer = localStorage.getItem(`ac.answer.${question.id}`) ?? '';
    images = JSON.parse(localStorage.getItem(imageKey) ?? '[]');
    loaded = true;
  });
  $effect(() => {
    if (!loaded) return;
    if (images.length && !question.answer) localStorage.setItem(imageKey, JSON.stringify(images));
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
      message.scrollIntoView({ block: 'start' });
    });
  });
  function fetchEvidence() { evidenceFailed = false; evidenceLoading = true; loadEvidence(question.id).then(page => { evidence = page; evidenceLoading = false; }).catch(() => { evidenceFailed = true; evidenceLoading = false; }); }
  $effect(() => { if (!showGrounds || !question.evidence_present || evidence || evidenceLoading || evidenceFailed) return; fetchEvidence(); });
  $effect(() => { if (loaded) localStorage.setItem(`ac.answer.${question.id}`, draft || answer); });
  async function respond(body: string) {
    problem = '';
    if (await send({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body, ...attachments(images) })) { if (answer === body) { answer = ''; draft = ''; localStorage.setItem(`ac.answer.${question.id}`, ''); } images = []; }
    else {
      const fresh = data.questions.find(q => q.id === question.id);
      problem = fresh?.state === 'stale' ? 'This question\'s premise changed; open the conversation and wait for the new question.'
        : 'The workspace refused it; read the current conversation before trying again.';
    }
  }
  async function respondWithSelection(option: string) {
    answerInput?.flush();
    const opinion = answer.trim();
    const body = opinion ? `${option}\n\n${opinion}` : option;
    await respond(body);
  }
  const cannotPost = $derived(disabled || uploading || (!answer.trim() && !composing && !images.length));
  async function postComment(opinionOnly: boolean) {
    problem = '';
    answerInput?.flush();
    const submitted = answer;
    const attached = images;
    const opinion = submitted.trim();
    if (!opinion && !images.length) return;
    if (await send({ operation: 'comment', opinion_only: opinionOnly, thread: question.thread, body: opinion, ...attachments(attached) })) {
      if (answer === submitted && !composing) {
        answerInput?.hide();
        answer = ''; draft = ''; localStorage.setItem(`ac.answer.${question.id}`, '');
      }
      images = images.filter(image => !attached.includes(image));
    }
  }
  const revealState = $derived(question.secret_shown ? 'shown' : revealHere ?? (question.secret_revealed ? 'issued' : 'none'));
  const recoveries = $derived(Math.max(question.secret_recoveries ?? 0, recoveriesHere));
  $effect(() => { if (question.secret_shown) secretValue = null; });
  const lostResponse = (e: unknown) => !(e instanceof Error) || ['TypeError', 'TimeoutError', 'AbortError', 'LostResponse'].includes(e.name);
  async function secretStep(asked: string, step: 'reveal' | 'recover' | 'shown') {
    const token = sessionStorage.getItem('ac.workspace.access') ?? '';
    const response = await fetch(`${root.replace(/\/$/, '')}/api/secret-reveal`, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body: JSON.stringify({ question: asked, step }), signal: AbortSignal.timeout(15000) });
    let result: { error?: unknown; reveal?: unknown; value?: unknown; recoveries?: unknown };
    try { result = await response.json(); } catch { throw Object.assign(new Error('The response was incomplete.'), { name: 'LostResponse' }); }
    if (question.id !== asked) return null;
    if (result.reveal === 'none' || result.reveal === 'issued' || result.reveal === 'shown') revealHere = result.reveal;
    if (typeof result.recoveries === 'number') recoveriesHere = result.recoveries;
    if (!response.ok) throw new Error(typeof result.error === 'string' ? result.error : 'Secret unavailable');
    return result;
  }
  async function revealSecret(step: 'reveal' | 'recover') {
    const asked = question.id;
    revealing = true; revealError = '';
    try {
      const result = await secretStep(asked, step);
      if (!result) return;
      if (typeof result.value !== 'string') throw new Error('Secret unavailable');
      secretValue = result.value;
    } catch (e) {
      if (question.id !== asked) return;
      if (lostResponse(e)) {
        if (revealHere !== 'shown') revealHere = 'issued';
        revealError = 'The response was lost; the secret may have been issued. Tap Recover secret to get it.';
      } else revealError = e instanceof Error ? e.message : String(e);
    }
    finally { if (question.id === asked) revealing = false; }
  }
  async function confirmShown() {
    if (document.visibilityState !== 'visible') return;
    const asked = question.id;
    secretValue = null; revealError = '';
    try { await secretStep(asked, 'shown'); }
    catch (e) {
      if (question.id !== asked) return;
      revealError = lostResponse(e) ? 'Hidden here. The confirmation may not have reached the server, so Recover stays available until it does.' : e instanceof Error ? e.message : String(e);
    }
  }
  function copySecret() { if (secretValue !== null) void navigator.clipboard.writeText(secretValue).catch(() => { revealError = 'Clipboard access was not available.'; }); }
  const replacement = $derived(data.questions.find(q => q.id === question.superseded_by));
  async function attach(files: File[]) {
    uploading = true; problem = ''; uploadTotal = files.length; uploadIndex = 0;
    try { for (const file of files) { uploadIndex += 1; if (images.length >= 8) throw new Error('An answer can include up to eight images.'); const image = await upload(file); images = [...images, image]; } }
    catch (e) { problem = e instanceof Error ? e.message : String(e); }
    finally { uploading = false; uploadTotal = 0; uploadIndex = 0; }
  }
  function paste(e: ClipboardEvent) { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void attach(files); } }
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
  {:else if question.state === 'stale'}<Notice id="question-stale" class="question-stale-line">This question's premise changed, so it must be asked again. Continue the conversation while main asks the new question.</Notice>{#if problem}<Notice id="question-problem" class="question-stale-line">{problem}</Notice>{/if}
  {:else if question.state === 'waiting'}<p class="muted">Waiting for {actorName(data, question.respondent)}.</p>
  {/if}
  <DecisionSubject {root} {data} {question} />
  {#if question.steps?.length}
    <ol class="steps" aria-label="Exact steps">{#each question.steps as step}<li>{step}</li>{/each}</ol>
  {/if}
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
  {#if question.secret && data.actor === 'commander' && question.state === 'yours'}
    <div class="secret">
      {#if secretValue !== null && !question.secret_shown}
        <Notice id="question-secret-shown" class="muted">Secret {question.secret.name} — not saved. Tap I have it once you hold it; until then it can be recovered.</Notice>
        <div class="secret-value"><code>{secretValue}</code><button type="button" onclick={copySecret}>Copy</button><button type="button" onclick={() => void confirmShown()}>I have it — hide</button></div>
      {:else if revealState === 'shown'}
        <p class="muted">Secret {question.secret.name} was already shown once.</p>
      {:else if revealState === 'issued'}
        <p class="muted">Secret {question.secret.name} waits for you to confirm holding it{recoveries ? ` (recovered ${recoveries} ${recoveries === 1 ? 'time' : 'times'})` : ''}. Recover it while this decision waits; each recovery is counted.</p>
        <button type="button" disabled={revealing} onclick={() => void revealSecret('recover')}>{revealing ? 'Recovering…' : 'Recover secret'}</button>
      {:else}
        <p class="muted">Needs vault secret {question.secret.name}. Reveal it once here; it is never saved in this conversation.</p>
        <button type="button" disabled={revealing} onclick={() => void revealSecret('reveal')}>{revealing ? 'Revealing…' : 'Reveal secret once'}</button>
      {/if}
      {#if revealError}<Notice id="question-secret-error" class="stale">{revealError}</Notice>{/if}
    </div>
  {/if}
  {#if question.state === 'yours'}
    <p class="eyebrow">YOUR DECISION</p>
    {#if elsewhere}
    {#if answer || images.length}<Notice id="question-saved-answer" class="question-saved-answer">Your saved answer is waiting in the conversation.</Notice>{/if}
    <ul class="choices" aria-label="Choices">{#each question.options as option}<li>{option}</li>{/each}</ul>
    <button type="button" class="elsewhere" onclick={elsewhere}>Answer in the conversation ↗</button>
    {:else}
    <p class="muted">Answers close this decision. Main reviews comments. Notes keep it open.</p>
    <div class="options">{#each question.options as option}<button disabled={disabled} onclick={() => void respondWithSelection(option)}>{option}</button>{/each}</div>
    <form onsubmit={e => { e.preventDefault(); answerInput?.flush(); void respond(answer); }}>
      <AnswerInput bind:this={answerInput!} bind:value={answer} bind:composing bind:draft placeholder="Your opinion (optional)" onpaste={paste}>
        {#if images.length}<div class="thumbs">{#each images as image, index}<span class="thumb">{#await loadImage(image.id)}…{:then url}<img src={url} alt="Attached" />{:catch}<Notice id="image-unavailable-inline" tag="span" class="muted">Image unavailable</Notice>{/await}<button type="button" aria-label="Remove attached image" onclick={() => images = images.filter((_, i) => i !== index)}>×</button></span>{/each}</div>{/if}
        <input bind:this={input} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images to the answer" onchange={() => { void attach([...input?.files ?? []]); if (input) input.value = ''; }} />
        <div class="actions">{#if uploading}<Notice id="composer-uploading" tag="span" class="question-uploading">Uploading image {uploadIndex} of {uploadTotal}…</Notice>{/if}<button type="button" class="attach" aria-label="Attach an image to the answer" disabled={uploading} onclick={() => input?.click()}>{#if uploading}…{:else}+<span> Image</span>{/if}</button>
          <button type="button" class="opinion" disabled={cannotPost} onclick={() => void postComment(true)}>Note only</button>
          {#if !images.length}<button type="button" disabled={cannotPost} onclick={() => void postComment(false)}>Comment</button>{/if}
          <button type="submit" aria-label="Send answer ↗" disabled={cannotPost}>Answer ↗</button>
        </div>{#if problem}<Notice id="question-problem" class="question-stale-line">{problem}</Notice>{/if}
      </AnswerInput>
    </form>
    {/if}
  {/if}
  {#if question.affects.length}<p class="muted">One shared choice affects {question.affects.length} related {question.affects.length === 1 ? 'responsibility' : 'responsibilities'}.</p><TargetLinks {data} targets={question.affects} {visit} label="Affected responsibilities" />{/if}
</section>
<style>
  .reason { overflow-wrap: anywhere; white-space: pre-wrap; }
  input[type=file] { display: none; }.thumbs { display: flex; flex-wrap: wrap; gap: var(--g2); }.thumb { display: flex; align-items: end; gap: var(--g0); }.thumb img { width: var(--width-thumb); height: 56px; object-fit: cover; border: 1px solid var(--line-strong); }.question { border-left: 5px solid var(--dim); }.question[data-state="yours"] { border-left-color: var(--need); }.options { display: flex; flex-wrap: wrap; gap: var(--g3); margin: var(--g4) 0; }.options button { text-align: left; font-size: var(--fs-body); padding: var(--g2) var(--g5); color: var(--fg); text-decoration: underline; box-shadow: inset 0 0 0 1px var(--fg); max-width: 100%; overflow-wrap: anywhere; }form { display: grid; gap: var(--g4); margin-top: var(--g6); }form button { justify-self: end; font-size: var(--fs-body); }form button[type=submit]:enabled { font-weight: 700; box-shadow: inset 0 0 0 2px var(--fg); }.eyebrow { margin: 0; font-size: var(--fs-ui); font-weight: 600; letter-spacing: .05em; color: var(--need); }.question :global(.question-stale-line) { font-size: var(--fs-ui); line-height: 1.6; color: var(--need); margin: 0; }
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
  .steps { margin: var(--g4) 0 0; padding-left: var(--g7); font-size: var(--fs-read); line-height: 1.6; overflow-wrap: anywhere; }
  .secret { margin-top: var(--g4); padding: var(--g5) var(--g7); border-left: 3px solid var(--line-strong); background: var(--surface); overflow-wrap: anywhere; }
  .secret button { min-height: var(--tap); padding: var(--g2) var(--g5); }
  .secret-value { display: flex; flex-wrap: wrap; align-items: center; gap: var(--g3); margin-top: var(--g3); }
  .secret-value code { font-size: var(--fs-body); user-select: all; }
  .attach { margin-right: auto; }
  :global(.question-uploading) { margin-right: auto; font-size: var(--fs-ui); color: var(--fg-muted); }
  .actions { display: flex; justify-content: flex-end; gap: var(--g4); flex-wrap: wrap; }
  @media (max-width: 650px), (pointer: coarse) {
    .question.board-card { padding: var(--g2) 0 var(--g2) var(--g3); border-top: 0; border-right: 0; border-bottom: 0; border-left-width: 3px; border-radius: 0; }
    .grounds { margin-top: var(--g3); padding: var(--g2) 0; border-left: 0; background: transparent; }
    .grounds-html :global(blockquote) { margin: var(--g2) 0; border-inline-start: 2px solid var(--line-strong); padding-inline-start: var(--g7); }
    .grounds-html :global(ol), .grounds-html :global(ul) { padding-inline-start: var(--g6); margin-block: var(--g2); }
    .attach { min-width: var(--tap); font-size: var(--fs-title); }
    .attach span { display: none; }
    .question:has(:global(.keyboard-open)) form { gap: var(--g1); }
    .actions { gap: var(--g1); }
    .actions button { padding-inline: var(--g1); }
    .options button, form button, .grounds-toggle { min-height: var(--tap); }
  }
</style>
