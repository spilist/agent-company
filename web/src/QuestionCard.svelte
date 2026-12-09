<script lang="ts">
  import { onMount } from 'svelte';
  import TargetLinks from './TargetLinks.svelte';
  import { actorName, type Question, type Submit, type Target, type Workspace } from './workspace.ts';
  let { data, question, send, disabled, visit }: { data: Workspace; question: Question; send: Submit; disabled: boolean; visit: (target: Target) => void } = $props();
  let answer = $state('');
  let loaded = $state(false);
  onMount(() => { answer = localStorage.getItem(`ac.answer.${question.id}`) ?? ''; loaded = true; });
  $effect(() => { if (loaded) localStorage.setItem(`ac.answer.${question.id}`, answer); });
  async function respond(body: string) { if (await send({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body }) && answer === body) answer = ''; }
</script>
<section class="question" data-state={question.state} aria-label="Decision in this conversation">
  {#if question.state === 'answered'}<p class="muted">Response recorded · this question is closed.</p>
  {:else if question.state === 'superseded'}<p class="muted">A later question replaces this one.</p>
  {:else if question.state === 'stale'}<p class="stale" role="status">New input changed this question's context. Continue the conversation while its owner updates the choice.</p>
  {:else if question.state === 'waiting'}<p class="muted">Waiting for {actorName(data, question.respondent)}.</p>
  {:else}
    <p class="eyebrow">YOUR DECISION</p>
    <div class="options">{#each question.options as option}<button disabled={disabled} onclick={() => void respond(option)}>{option}</button>{/each}</div>
    <form onsubmit={e => { e.preventDefault(); void respond(answer); }}><label>Your answer<textarea rows="2" bind:value={answer} placeholder="Or explain it in your own words…" required></textarea></label><button disabled={disabled || !answer.trim()}>Send answer ↗</button></form>
  {/if}
  {#if question.affects.length}<p class="muted">One shared choice affects {question.affects.length} related {question.affects.length === 1 ? 'responsibility' : 'responsibilities'}.</p><TargetLinks {data} targets={question.affects} {visit} label="Affected responsibilities" />{/if}
</section>
<style>.question { padding: 12px 16px; border: 1px solid #c9c9c9; border-left: 5px solid #999; border-radius: 8px; background: #fff; margin-top: 12px; }.question[data-state="yours"] { border-left-color: #d1242f; }.options { display: flex; flex-wrap: wrap; gap: 8px; margin: 10px 0; }.options button { text-align: left; font-size: 14px; padding: 6px 12px; color: #1a4fa0; border-color: #1a4fa0; }form { display: grid; gap: 10px; margin-top: 14px; }form button { justify-self: end; font-size: 13px; }form button:not(:disabled) { background: #1a5fb4; color: #fff; border-color: #1a5fb4; }.eyebrow { margin: 0; font-size: 13px; font-weight: 600; color: #d1242f; }.stale { font-size: 12px; line-height: 1.6; color: #7a4a00; margin: 0; }</style>
