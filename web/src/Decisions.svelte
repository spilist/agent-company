<script lang="ts">
  import DecisionHistory from './DecisionHistory.svelte';
  import DecisionPush from './DecisionPush.svelte';
  import DecisionSubject from './DecisionSubject.svelte';
  import Notice from './Notice.svelte';
  import { productOfThread } from './products.ts';
  import { onMount, type Snippet } from 'svelte';
  import { actorName, addressOf, hasGrounds, keyOfTarget, parentTitle, placeOf, repositoryAddress, threadTitle, type Listing, type Question, type Target, type Workspace } from './workspace.ts';
  // With `grounds`, a card opens in place: its whole question and what `grounds` draws for it, without the conversation; `follow` hears each open and close.
  let { archive, loadHistory, data, root, open, visit, at, repository = '', enter, push, grounds, follow }: { follow?: (question: Question, open: boolean) => void; archive?: Workspace; loadHistory?: () => void; data: Listing; push?: { endpoint: string; token: string }; repository?: string; enter?: (slug: string) => void; root: string; open: (thread: string, decision?: string) => void; visit: (target: Target) => void; at?: number; grounds?: Snippet<[Question]> } = $props();
  let expanded = $state(false);
  export function showHistory() { expanded = true; }
  let opened = $state<string[]>([]);
  let clock = $state(Date.now());
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  let board = $state<HTMLElement | null>(null);
  let goalsSeen = $state(false), goalsVisible = $state(false);
  // The shortcut is for goals that are not already on screen; it appears only when the board has goals and they leave the viewport.
  onMount(() => {
    const stage = board?.closest('main');
    if (!stage) return;
    let observed: Element | null = null;
    const visible = (goals: Element) => {
      const rect = goals.getBoundingClientRect(), style = getComputedStyle(goals);
      return style.display !== 'none' && style.visibility !== 'hidden' && rect.width > 0 && rect.height > 0 && rect.bottom > 0 && rect.top < innerHeight && rect.right > 0 && rect.left < innerWidth;
    };
    const observer = new IntersectionObserver(entries => { const entry = entries.at(-1); if (entry) goalsVisible = entry.isIntersecting; });
    const sync = () => {
      const goals = stage.querySelector('.goals');
      if (goals === observed) return;
      observed = goals; observer.disconnect();
      goalsSeen = !!goals; goalsVisible = goals ? visible(goals) : false;
      if (goals) observer.observe(goals);
    };
    sync();
    const mutations = new MutationObserver(sync);
    mutations.observe(stage, { childList: true, subtree: true });
    return () => { mutations.disconnect(); observer.disconnect(); };
  });
  // At the company every repository's decisions are listed; inside a repository, its own.
  const cards = $derived((data.decisions ?? []).filter(listed => !repository || listed.repository === repository).flatMap(listed => {
    const question = data.questions.find(q => q.id === listed.question); const thread = data.threads.find(t => t.id === listed.thread);
    return question && thread ? [{ question, thread, goal: data.goals.find(g => g.mission === listed.goal), repository: listed.repository }] : [];
  }));
  const also = $derived(data.threads.filter(t => t.status.also_needs_me && (!repository || productOfThread(data, t.id) === repository)));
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
  function navigate(event: MouseEvent, href: string, question: Question) {
    inside(event, () => {
      history.pushState(history.state, '', href);
      open(question.thread, question.id);
    });
  }
  function toGoals(button: HTMLButtonElement) {
    const goals = button.closest('main')?.querySelector<HTMLElement>('.goals');
    if (!goals) return;
    goals.tabIndex = -1;
    goals.scrollIntoView({ block: 'start' });
    goals.focus({ preventScroll: true });
  }
</script>

<section class="decisions board-section" aria-label="Decisions waiting for you" bind:this={board}>
  <p class="head section-title"><strong>Decisions</strong>{#if cards.length}<span>{cards.length} waiting</span>{:else if also.length}<span>{also.length} {also.length === 1 ? 'conversation needs' : 'conversations need'} you</span>{:else}<span class="none">No decision is waiting for you.</span>{/if}
    {#if archive || loadHistory}<button class="past" aria-expanded={expanded} onclick={loadHistory ?? (() => expanded = !expanded)}>History</button>{/if}
    {#if (archive || loadHistory) && goalsSeen && !goalsVisible}<button class="past to-goals" onclick={e => toGoals(e.currentTarget)}>Go to goals<span aria-hidden="true"> ↓</span></button>{/if}
  </p>
  {#if push}<DecisionPush {...push} {root} {data} pending={cards.some(card => card.question.state !== 'mending')} />{/if}
  {#if expanded && archive}
    <DecisionHistory data={archive} {root} {repository} {navigate} />
  {/if}
  {#each cards as { question, thread, goal, repository: home } (question.id)}
    {@const board = goal ? { kind: 'mission' as const, id: goal.mission } : thread.target}
    {@const href = `${addressOf(data, root, placeOf(data, thread), thread.id)}?decision=${encodeURIComponent(question.id)}`}
    {@const since = rootSince(question)}
    {@const excerpt = question.body.split('\n', 1)[0].slice(0, 100)}
    {@const whole = !!grounds && opened.includes(question.id)}
    <article class="decision board-card" class:mending-card={question.state === 'mending'} data-decision={question.id}>
      <p class="ask" class:whole><span id={`preview-${question.id}`}>{excerpt}</span>{question.body.slice(excerpt.length)}</p>
      <DecisionSubject {root} {data} {question} />
      <a class="grounds" {href} aria-describedby={`preview-${question.id}`} aria-expanded={grounds ? whole : undefined} onclick={e => grounds
        ? inside(e, () => { const was = whole; opened = was ? opened.filter(id => id !== question.id) : [...opened, question.id]; follow?.(question, !was); })
        : navigate(e, href, question)}>{whole ? 'Close' : hasGrounds(question) ? 'Read grounds' : 'Open decision'} <span aria-hidden="true">{grounds ? (whole ? '▴' : '▾') : '↗'}</span></a>
      {#if whole}{@render grounds!(question)}{/if}
      <p class="facts">
        {#if question.state === 'mending'}<Notice id="decision-mending" tag="b" class="mending-status">Redoing with {actorName(data, question.actor)}{thread.status.state === 'question_stale' ? ' · Premise changed' : ''}</Notice>{/if}
        {#if question.supersedes}<span class="replaces">This question replaces an earlier decision.</span>{/if}
        <time datetime={since} title={new Date(since).toLocaleString()}>Waiting {waited(since)}</time>
        {#if home && !repository}
          {@const middle = Math.ceil(home.length / 2)}
          <span class="name"><span class="label">Repository</span> <a class="product" aria-label={home} href={repositoryAddress(root, home)} title={home} onclick={e => inside(e, () => enter?.(home))}><span>{home.slice(0, middle)}</span><span><bdi dir="ltr">{home.slice(middle)}</bdi></span></a></span>
        {/if}
        <span class="name"><span class="label">{goal ? 'Goal' : 'Board'}</span> <a href={addressOf(data, root, keyOfTarget(data, board))} title={goal?.title ?? parentTitle(data, thread.target)} onclick={e => inside(e, () => visit(board))}>{goal?.title ?? parentTitle(data, thread.target)}</a></span>
      </p>
    </article>
  {/each}
  {#each also as thread (thread.id)}
    <a class="also" data-also={thread.id} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{thread.status.label}</b><span>{threadTitle(data, thread)} ↗</span></a>
  {/each}
</section>

<style>
  .past.to-goals { margin-left: 0; }
  :global(main.workspace .goals:focus-visible) { outline-offset: -2px; }
  .head { gap: 0 var(--g3); align-items: center; }
  .past { margin: calc(-1 * var(--g3)) 0 calc(-1 * var(--g3)) auto; min-height: var(--tap); padding: 0; border: 0; background: transparent; text-decoration: underline; }
  .none { color: var(--dim); }
  @media (max-width: 500px) { .none { order: 1; flex-basis: 100%; } }
  .decision { border-left: 6px solid var(--need); display: grid; gap: var(--g3); }
  .ask { margin: 0; font-size: var(--fs-read); line-height: 1.5; color: var(--fg); white-space: pre-line; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; }
  .ask.whole { display: block; -webkit-line-clamp: none; line-clamp: none; overflow: visible; }
  .grounds { display: inline-flex; align-items: center; justify-self: start; gap: var(--g2); padding: var(--g2) var(--g5); min-height: var(--tap); border-radius: var(--r); border: 1px solid var(--fg); color: var(--fg); font-weight: 600; text-decoration: none; }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { .grounds:hover { background: var(--fg); color: var(--bg); } }
  .grounds:focus-visible { background: var(--fg); color: var(--bg); }
  .mending-card { border-left-color: var(--line-strong); }
  .facts { display: flex; align-items: center; flex-wrap: wrap; gap: 0 var(--g4); margin: 0; font-size: var(--fs-ui); color: var(--dim); min-width: 0; }
  .facts a, .facts :global(.mending-status) { overflow-wrap: anywhere; }
  time { color: var(--need); font-weight: 600; white-space: nowrap; display: inline-block; min-width: var(--width-clock); }
  .also { display: flex; flex-wrap: wrap; gap: 0 var(--g4); margin-top: var(--g2); padding: var(--g1) 0 var(--g1) var(--g5); border-left: 3px solid var(--need); text-decoration: none; overflow-wrap: anywhere; }
  .also b { color: var(--need); font-weight: 600; }
  @media (max-width: 650px), (pointer: coarse) {
    .facts { display: grid; grid-template-columns: max-content minmax(0, max-content) minmax(0, 1fr); }
    .facts:has(.name + .name) { grid-template-columns: max-content minmax(0, max-content) minmax(0, max-content) minmax(0, 1fr); }
    .facts :global(.mending-status), .facts .replaces { grid-column: 1 / -1; }
    .facts .name { position: relative; min-width: 0; display: flex; align-items: center; gap: var(--g2); }
    .facts .label { flex: none; white-space: nowrap; }
    .facts a { display: block; min-width: 0; line-height: var(--tap); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    /* When the name cannot fit, give each end the full width of the same touch target. */
    .facts .product { display: flex; flex-wrap: wrap; align-content: center; min-height: var(--tap); line-height: calc(var(--tap) / 2); }
    .product span { overflow: hidden; text-overflow: ellipsis; }
    .product span + span { direction: rtl; }
    .also { padding-top: var(--g6); padding-bottom: var(--g6); }
  }
  @media (max-width: 375px) {
    .facts:has(.name + .name) { column-gap: var(--g1); grid-template-columns: max-content minmax(0, 2fr) minmax(var(--tap), 1fr); }
  }
  @media (max-width: 650px) {
    .facts .label { position: absolute; inset: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  }
</style>
