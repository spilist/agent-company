<script lang="ts">
  import { onMount } from 'svelte';
  import TargetLinks from './TargetLinks.svelte';
  import { actorName, type Question, type Submit, type Target, type Workspace } from './workspace.ts';
  // `plain` draws the answer controls alone, for a card that already shows the question and says whose decision it is.
  let { data, question, send, disabled, visit, plain = false }: { data: Workspace; question: Question; send: Submit; disabled: boolean; visit: (target: Target) => void; plain?: boolean } = $props();
  let answer = $state('');
  let loaded = $state(false);
  onMount(() => { answer = localStorage.getItem(`ac.answer.${question.id}`) ?? ''; loaded = true; });
  $effect(() => { if (loaded) localStorage.setItem(`ac.answer.${question.id}`, answer); });
  async function respond(body: string) { if (await send({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body }) && answer === body) answer = ''; }
</script>
<section class="question" class:plain data-state={question.state} aria-label={plain ? 'Answer this decision' : 'Decision in this conversation'}>
  {#if question.state === 'answered'}<p class="muted">Response recorded · this question is closed.</p>
  {:else if question.state === 'superseded'}<p class="muted">A later question replaces this one.</p>
  {:else if question.state === 'stale'}<p class="stale" role="status">New input changed this question's context. Continue the conversation while its owner updates the choice.</p>
  {:else if question.state === 'waiting'}<p class="muted">Waiting for {actorName(data, question.respondent)}.</p>
  {:else}
    {#if !plain}<p class="eyebrow">YOUR DECISION</p>{/if}
    {#if question.options.length}<div class="options">{#each question.options as option}<button disabled={disabled} onclick={() => void respond(option)}>{option}</button>{/each}</div>{/if}
    <form onsubmit={e => { e.preventDefault(); void respond(answer); }}><label>Your answer<textarea rows="2" bind:value={answer} placeholder="Or explain it in your own words…" required></textarea></label><button disabled={disabled || !answer.trim()}>Send answer ↗</button></form>
  {/if}
  {#if question.affects.length}<p class="muted">One shared choice affects {question.affects.length} related {question.affects.length === 1 ? 'responsibility' : 'responsibilities'}.</p><TargetLinks {data} targets={question.affects} {visit} label="Affected responsibilities" />{/if}
</section>
<style>.question { padding: 12px 16px; border: 1px solid var(--line-strong); border-left: 5px solid var(--dim); border-radius: var(--r-l); background: var(--row); margin-top: 12px; }.question[data-state="yours"] { border-left-color: var(--need); }.question.plain { padding: 0; border: 0; margin-top: 0; background: none; }.plain .options { margin-top: 0; }.options { display: flex; flex-wrap: wrap; gap: var(--g3); margin: 10px 0; }.options button { text-align: left; font-size: var(--fs-body); padding: 6px 12px; color: var(--work); box-shadow: inset 0 0 0 1px var(--work); }form { display: grid; gap: var(--g4); margin-top: 14px; }form button { justify-self: end; font-size: var(--fs-body); }form button:not(:disabled) { background: var(--accent-bg); color: var(--accent-fg); }.eyebrow { margin: 0; font-size: var(--fs-ui); font-weight: 600; letter-spacing: .05em; color: var(--need); }.stale { font-size: var(--fs-ui); line-height: 1.6; color: var(--need); margin: 0; }
  @media (max-width: 650px), (pointer: coarse) { .options button, form button { min-height: var(--tap); }textarea { font-size: var(--fs-input); } }</style>
