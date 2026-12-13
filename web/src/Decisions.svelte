<script lang="ts">
  import DecisionPush from './DecisionPush.svelte';
  import DecisionSubject from './DecisionSubject.svelte';
  import { onMount } from 'svelte';
  import { actorName, addressOf, hasGrounds, keyOfTarget, parentTitle, placeOf, repositoryAddress, repositoryOf, threadTitle, type Question, type Target, type Workspace } from './workspace.ts';
  let { data, root, open, visit, at, repository = '', enter, push }: { data: Workspace; push?: { endpoint: string; token: string }; repository?: string; enter?: (slug: string) => void; root: string; open: (thread: string, decision?: string) => void; visit: (target: Target) => void; at?: number } = $props();
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  // At the company every repository's decisions are listed; inside a repository, its own.
  const cards = $derived((data.decisions ?? []).filter(listed => !repository || listed.repository === repository).flatMap(listed => {
    const question = data.questions.find(q => q.id === listed.question); const thread = data.threads.find(t => t.id === listed.thread);
    return question && thread ? [{ question, thread, goal: data.goals.find(g => g.mission === listed.goal), repository: listed.repository }] : [];
  }));
  const also = $derived(data.threads.filter(t => t.status.also_needs_me && (!repository || repositoryOf(data, placeOf(data, t)) === repository)));
  function waited(since: string): string {
    const minutes = Math.max(0, Math.floor(((at ?? clock) - Date.parse(since)) / 60000));
    const [days, hours] = [Math.floor(minutes / 1440), Math.floor(minutes / 60) % 24];
    return days ? `${days}d ${hours}h` : hours ? `${hours}h ${minutes % 60}m` : `${minutes}m`;
  }
  function rootSince(question: Question): string {
    let current = question;
    for (let i = 0; i < 64 && current.supersedes; i++) {
      const prior = data.questions.find(q => q.id === current.supersedes);
      if (!prior) break;
      current = prior;
    }
    return current.recorded_at;
  }
  function inside(e: MouseEvent, go: () => void) { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); }
</script>

{#if push}<DecisionPush {...push} {root} {data} pending={cards.some(card => card.question.state !== 'mending')} />{/if}
<section class="decisions board-section" aria-label="Decisions waiting for you">
  <p class="head section-title"><strong>Decisions</strong>{#if cards.length}<span>{cards.length} waiting</span>{:else}<span class="none">No decision is waiting for you.</span>{/if}</p>
  {#each cards as { question, thread, goal, repository: home } (question.id)}
    {@const board = goal ? { kind: 'mission' as const, id: goal.mission } : thread.target}
    {@const href = `${addressOf(data, root, placeOf(data, thread), thread.id)}?decision=${encodeURIComponent(question.id)}`}
    {@const since = rootSince(question)}
    {@const excerpt = question.body.split('\n', 1)[0].slice(0, 100)}
    <article class="decision board-card" class:mending-card={question.state === 'mending'} data-decision={question.id}>
      <p class="ask"><span id={`preview-${question.id}`}>{excerpt}</span>{question.body.slice(excerpt.length)}</p>
      <DecisionSubject {root} {data} {question} />
      <a class="grounds" {href} aria-describedby={`preview-${question.id}`} onclick={e => inside(e, () => {
        history.pushState(history.state, '', href);
        open(thread.id, question.id);
      })}>{hasGrounds(question) ? 'Read grounds' : 'Open decision'} <span aria-hidden="true">↗</span></a>
      <p class="facts">
        {#if question.state === 'mending'}<b role="status">Redoing with {actorName(data, question.actor)}{thread.status.state === 'question_stale' ? ' · Premise changed' : ''}</b>{/if}
        {#if question.supersedes}<span class="replaces">This question replaces an earlier decision.</span>{/if}
        <time datetime={since} title={new Date(since).toLocaleString()}>Waiting {waited(since)}</time>
        <span class="board"><span class="label">{goal ? 'Goal' : 'Board'}</span> <a href={addressOf(data, root, keyOfTarget(data, board))} title={goal?.title ?? parentTitle(data, thread.target)} onclick={e => inside(e, () => visit(board))}>{goal?.title ?? parentTitle(data, thread.target)}</a></span>
        {#if home && !repository}<span class="home"><span class="label">Repository</span> <a href={repositoryAddress(root, home)} title={home} onclick={e => inside(e, () => enter?.(home))}>{home}</a></span>{/if}
      </p>
    </article>
  {/each}
  {#each also as thread (thread.id)}
    <a class="also" data-also={thread.id} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{thread.status.label}</b><span>{threadTitle(data, thread)} ↗</span></a>
  {/each}
</section>

<style>
  .none { color: var(--dim); }
  .decision { border-left: 6px solid var(--need); display: grid; gap: var(--g3); }
  .ask { margin: 0; font-size: var(--fs-read); line-height: 1.5; color: var(--fg); white-space: pre-line; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; }
  .grounds { display: inline-flex; align-items: center; justify-self: start; gap: var(--g2); padding: var(--g2) var(--g5); min-height: var(--tap); border-radius: var(--r); border: 1px solid var(--fg); color: var(--fg); font-weight: 600; text-decoration: none; }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { .grounds:hover { background: var(--fg); color: var(--bg); } }
  .grounds:focus-visible { background: var(--fg); color: var(--bg); }
  .mending-card { border-left-color: var(--line-strong); }
  .facts { display: flex; align-items: center; flex-wrap: wrap; gap: 0 var(--g4); margin: 0; font-size: var(--fs-ui); color: var(--dim); min-width: 0; }
  .facts a, .facts b { overflow-wrap: anywhere; }
  time { color: var(--need); font-weight: 600; white-space: nowrap; display: inline-block; min-width: var(--width-clock); }
  .also { display: flex; flex-wrap: wrap; gap: 0 var(--g4); margin-top: var(--g2); padding: var(--g1) 0 var(--g1) var(--g5); border-left: 3px solid var(--need); text-decoration: none; overflow-wrap: anywhere; }
  .also b { color: var(--need); font-weight: 600; }
  @media (max-width: 650px), (pointer: coarse) {
    .facts { display: grid; grid-template-columns: auto minmax(0, 1fr); }
    .facts:has(.home) { grid-template-columns: auto minmax(var(--width-goal-name), 1fr) auto; }
    .also { padding-top: var(--g6); padding-bottom: var(--g6); }
    .facts b, .facts .replaces { grid-column: 1 / -1; }
    .facts .board, .facts .home { position: relative; min-width: 0; display: flex; align-items: center; gap: var(--g2); }
    .facts a { display: block; min-width: 0; line-height: var(--tap); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  }
  @media (max-width: 650px) {
    .facts:has(.home) { grid-template-columns: auto minmax(0, 1fr) fit-content(22%); }
    .facts .label { position: absolute; inset: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  }
</style>
