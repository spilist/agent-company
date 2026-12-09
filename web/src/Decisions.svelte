<script lang="ts">
  import { onMount } from 'svelte';
  import QuestionCard from './QuestionCard.svelte';
  import { actorName, addressOf, parentTitle, threadTitle, type Submit, type Target, type Workspace } from './workspace.ts';
  // The server lists what waits, longest first; this draws that list and counts nothing itself. `at` fixes the clock for a specimen.
  let { data, root, send, disabled, open, visit, at }: { data: Workspace; root: string; send: Submit; disabled: boolean; open: (thread: string) => void; visit: (target: Target) => void; at?: number } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  const cards = $derived((data.decisions ?? []).flatMap(listed => {
    const question = data.questions.find(q => q.id === listed.question); const thread = data.threads.find(t => t.id === listed.thread);
    return question && thread ? [{ question, thread, goal: data.goals.find(g => g.mission === listed.goal) }] : [];
  }));
  const also = $derived(data.threads.filter(t => t.status.also_needs_me));
  function waited(since: string): string {
    const minutes = Math.max(0, Math.floor(((at ?? clock) - Date.parse(since)) / 60000));
    const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
    return days ? `${days}d ${hours}h` : hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
  }
  // A plain press moves inside the page; the address stays a link that can be copied or opened elsewhere.
  function inside(e: MouseEvent, go: () => void) { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); }
</script>

<section class="decisions" aria-label="Decisions waiting for you">
  <p class="head"><strong>Decisions</strong>{#if cards.length + also.length}<span class="count">{cards.length + also.length} waiting for you</span>{:else}<span class="none">No decision is waiting for you.</span>{/if}</p>
  {#each cards as { question, thread, goal } (question.id)}
    {@const board = goal ? { kind: 'mission' as const, id: goal.mission } : thread.target}
    <article class="decision" data-decision={question.id} aria-label={`Decision: ${question.body}`}>
      <p class="prose ask">{question.body}</p>
      <p class="facts"><time datetime={question.recorded_at} title={new Date(question.recorded_at).toLocaleString()}>Waiting {waited(question.recorded_at)}</time><span>{goal ? 'Goal' : 'Board'} <a href={addressOf(root, board)} onclick={e => inside(e, () => visit(board))}>{goal?.title ?? parentTitle(data, thread.target)}</a></span><span>{actorName(data, question.actor)} asked in <a class="grounds" href={addressOf(root, thread.target, thread.id)} onclick={e => inside(e, () => open(thread.id))}>{threadTitle(data, thread)} ↗</a></span></p>
      <QuestionCard {data} {question} {send} {disabled} {visit} plain />
    </article>
  {/each}
  {#each also as thread (thread.id)}
    <a class="also" data-also={thread.id} href={addressOf(root, thread.target, thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{thread.status.label}</b><span>{threadTitle(data, thread)} ↗</span></a>
  {/each}
</section>

<style>
  .decisions { padding: 4px 0 10px; border-bottom: 1px solid var(--line); font-size: var(--fs-body); }
  .head { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g5); margin: 0; }
  strong { font-size: var(--fs-read); letter-spacing: .03em; }
  .count { color: var(--need); font-weight: 600; }.none { color: var(--dim); }
  .decision { max-width: 720px; margin-top: 8px; padding: 10px 12px; border-left: 3px solid var(--need); background: var(--row); display: grid; gap: var(--g3); }
  .ask { margin: 0; font-size: var(--fs-read); color: var(--fg); }
  .facts { display: flex; flex-wrap: wrap; gap: 2px var(--g5); margin: 0; font-size: var(--fs-ui); color: var(--dim); overflow-wrap: anywhere; }
  time { color: var(--need); font-weight: 600; white-space: nowrap; }
  .also { display: flex; flex-wrap: wrap; gap: 0 var(--g4); max-width: 720px; margin-top: 6px; padding: 3px 0 3px 12px; border-left: 3px solid var(--need); text-decoration: none; overflow-wrap: anywhere; }
  .also b { color: var(--need); font-weight: 600; }
  /* A link's touch area grows to 44px without making its line taller. */
  @media (max-width: 650px), (pointer: coarse) { .facts a { display: inline-block; padding: 14px 0; margin: -14px 0; }.also { padding-top: 13px; padding-bottom: 13px; } }
</style>
