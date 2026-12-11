<script lang="ts">
  import { onMount } from 'svelte';
  import AnswerInput from './AnswerInput.svelte';
  import TargetLinks from './TargetLinks.svelte';
  import { actorName, type ImageRef, type Question, type Submit, type Target, type Workspace } from './workspace.ts';
  let { data, question, send, disabled, visit, upload, loadImage }: { data: Workspace; question: Question; send: Submit; disabled: boolean; visit: (target: Target) => void; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string> } = $props();
  let answer = $state('');
  let keyboardOpen = $state(false);
  let composing = $state('');
  let draft = $state('');
  let answerInput = $state<AnswerInput>();
  let images = $state<ImageRef[]>([]);
  let uploading = $state(false);
  let problem = $state('');
  let input = $state<HTMLInputElement>();
  let loaded = $state(false);
  onMount(() => { answer = localStorage.getItem(`ac.answer.${question.id}`) ?? ''; loaded = true; });
  $effect(() => { if (loaded) localStorage.setItem(`ac.answer.${question.id}`, draft || answer); });
  async function respond(body: string) {
    const sent = images.map(i => i.id);
    if (await send({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body, images: sent.length ? sent : undefined })) { if (answer === body) { answer = ''; draft = ''; localStorage.setItem(`ac.answer.${question.id}`, ''); } images = []; }
  }
  async function attach(files: File[]) {
    uploading = true; problem = '';
    try { for (const file of files) { if (images.length >= 8) throw new Error('An answer can include up to eight images.'); images = [...images, await upload(file)]; } }
    catch (e) { problem = e instanceof Error ? e.message : String(e); }
    finally { uploading = false; }
  }
  function paste(e: ClipboardEvent) { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void attach(files); } }
</script>
<section class="question" class:keyboard-open={keyboardOpen} data-state={question.state} aria-label="Decision in this conversation">
  {#if question.state === 'answered'}<p class="muted">Response recorded · this question is closed.</p>
  {:else if question.state === 'superseded'}<p class="muted">A later question replaces this one.</p>
  {:else if question.state === 'stale'}<p class="stale" role="status">This question's premise changed, so it must be asked again. Continue the conversation while its owner asks the new question.</p>
  {:else if question.state === 'waiting'}<p class="muted">Waiting for {actorName(data, question.respondent)}.</p>
  {:else}
    <p class="eyebrow">YOUR DECISION</p>
    <div class="options">{#each question.options as option}<button disabled={disabled} onclick={() => void respond(option)}>{option}</button>{/each}</div>
    <form onsubmit={e => { e.preventDefault(); answerInput?.flush(); void respond(answer); }}><AnswerInput bind:this={answerInput!} bind:value={answer} bind:composing bind:draft bind:open={keyboardOpen} onpaste={paste}>
      {#if images.length}<div class="thumbs">{#each images as image (image.id)}<span class="thumb">{#await loadImage(image.id)}…{:then url}<img src={url} alt="Attached" />{:catch}Image unavailable{/await}<button type="button" aria-label="Remove attached image" onclick={() => images = images.filter(i => i.id !== image.id)}>×</button></span>{/each}</div>{/if}
      <input bind:this={input} type="file" accept="image/png,image/jpeg,image/gif,image/webp" multiple tabindex="-1" aria-label="Attach images to the answer" onchange={() => { void attach([...input?.files ?? []]); if (input) input.value = ''; }} />
      <div class="actions"><button type="button" class="attach" aria-label="Attach an image to the answer" disabled={uploading} onclick={() => input?.click()}>{uploading ? '…' : '＋ Image'}</button><button disabled={disabled || uploading || (!answer.trim() && !composing && !images.length)}>Send answer ↗</button></div>{#if problem}<p class="stale" role="alert">{problem}</p>{/if}</AnswerInput></form>
  {/if}
  {#if question.affects.length}<p class="muted">One shared choice affects {question.affects.length} related {question.affects.length === 1 ? 'responsibility' : 'responsibilities'}.</p><TargetLinks {data} targets={question.affects} {visit} label="Affected responsibilities" />{/if}
</section>
<style>
  input[type=file] { display: none; }.thumbs { display: flex; flex-wrap: wrap; gap: var(--g2); }.thumb { display: flex; align-items: end; gap: 2px; }.thumb img { width: 56px; height: 56px; object-fit: cover; border: 1px solid var(--line-strong); }.question { padding: 12px 16px; border: 1px solid var(--line-strong); border-left: 5px solid var(--dim); border-radius: var(--r-l); background: var(--row); margin-top: 12px; }.question[data-state="yours"] { border-left-color: var(--need); }.options { display: flex; flex-wrap: wrap; gap: var(--g3); margin: 10px 0; }.options button { text-align: left; font-size: var(--fs-body); padding: 6px 12px; color: var(--fg); text-decoration: underline; box-shadow: inset 0 0 0 1px var(--fg); max-width: 100%; overflow-wrap: anywhere; }form { display: grid; gap: var(--g4); margin-top: 14px; }form button { justify-self: end; font-size: var(--fs-body); }form button:not(:disabled) { font-weight: 700; box-shadow: inset 0 0 0 2px var(--fg); }.eyebrow { margin: 0; font-size: var(--fs-ui); font-weight: 600; letter-spacing: .05em; color: var(--need); }.stale { font-size: var(--fs-ui); line-height: 1.6; color: var(--need); margin: 0; }
  .actions { display: flex; justify-content: flex-end; gap: var(--g4); }
  @media (max-width: 650px), (pointer: coarse) { .options button, form button { min-height: var(--tap); } :global(.pane:has(.question.keyboard-open) > .composer) { display: none; } }</style>
