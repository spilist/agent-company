<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { actorName, addressOf, keyOfTarget, parentTitle, placeOf, repositoryAddress, repositoryOf, threadTitle, type Question, type Submit, type Target, type Workspace } from './workspace.ts';
  let { data, root, send, disabled, open, visit, at, repository = '', enter }: { data: Workspace; repository?: string; enter?: (slug: string) => void; root: string; send: Submit; disabled: boolean; open: (thread: string) => void; visit: (target: Target) => void; at?: number } = $props();
  let clock = $state(Date.now());
  let changed = $state<{ thread: string; place: number } | null>(null);
  onMount(() => { const timer = setInterval(() => clock = Date.now(), 30000); return () => clearInterval(timer); });
  // At the company every repository's decisions are listed; inside a repository, its own.
  const cards = $derived((data.decisions ?? []).filter(listed => !repository || listed.repository === repository).flatMap(listed => {
    const question = data.questions.find(q => q.id === listed.question); const thread = data.threads.find(t => t.id === listed.thread);
    return question && thread ? [{ question, thread, goal: data.goals.find(g => g.mission === listed.goal), repository: listed.repository }] : [];
  }));
  const also = $derived(data.threads.filter(t => t.status.also_needs_me && (!repository || repositoryOf(data, placeOf(data, t)) === repository)));
  const owed = $derived((data.owed_replies ?? []).flatMap(reply => {
    const thread = data.threads.find(t => t.id === reply.thread);
    return thread && (!repository || repositoryOf(data, placeOf(data, thread)) === repository) ? [{ reply, thread }] : [];
  }));
  const lost = $derived(changed && data.threads.find(t => t.id === changed!.thread));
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
  function redoReason(question: Question): string {
    if (!question.supersedes) return '';
    const old = data.questions.find(q => q.id === question.supersedes);
    const from = old?.recorded_at ?? '';
    const reasons = data.comments
      .filter(c => c.thread === question.thread && c.body.startsWith('Redo this decision: ') && (!from || c.recorded_at >= from))
      .sort((a, b) => a.recorded_at.localeCompare(b.recorded_at));
    const last = reasons.at(-1);
    return last ? last.body.slice('Redo this decision: '.length) : '';
  }
  let mendReasons = $state<Record<string, string>>({});
  let mendOpen = $state<Record<string, boolean>>({});
  async function requestMend(question: Question) {
    const reason = (mendReasons[question.id] ?? '').trim();
    if (!reason) return;
    if (await send({ operation: 'request_mend', thread: question.thread, question: question.id, reason })) {
      mendReasons = { ...mendReasons, [question.id]: '' };
      mendOpen = { ...mendOpen, [question.id]: false };
    }
  }
  function inside(e: MouseEvent, go: () => void) { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); }
  let opinions = $state<Record<string, string | undefined>>({});
  let bodies = $state<Record<string, boolean>>({});
  function opinionOf(question: Question) { return opinions[question.id] ?? localStorage.getItem(`ac.answer.${question.id}`) ?? ''; }
  function writeOpinion(question: Question, value: string) { opinions = { ...opinions, [question.id]: value }; localStorage.setItem(`ac.answer.${question.id}`, value); }
  async function choose(question: Question, option: string, place: number) {
    changed = null;
    const opinion = opinionOf(question).trim();
    const body = opinion ? `${option}\n\n${opinion}` : option;
    const sent = await send({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body });
    if (sent) writeOpinion(question, '');
    if (!sent && !data.decisions?.some(d => d.question === question.id)) changed = { thread: question.thread, place };
  }
  async function opinionOnly(question: Question, place: number) {
    changed = null;
    const opinion = opinionOf(question).trim();
    if (!opinion) return;
    const sent = await send({ operation: 'comment', thread: question.thread, body: opinion });
    if (sent) writeOpinion(question, '');
    if (!sent) changed = { thread: question.thread, place };
  }
</script>

{#snippet refused()}
  <p class="changed" role="status">This question changed; {#if lost}<a href={addressOf(data, root, placeOf(data, lost), lost.id)} onclick={e => inside(e, () => { open(lost.id); changed = null; })}>open the conversation</a>{:else}open the conversation{/if}</p>
{/snippet}

<section class="decisions" aria-label="Decisions waiting for you">
  <p class="head"><strong>Decisions</strong>{#if !cards.length}<span class="none">No decision is waiting for you.</span>{/if}</p>
  {#each cards as { question, thread, goal, repository: home }, place (question.id)}
    {@const board = goal ? { kind: 'mission' as const, id: goal.mission } : thread.target}
    {@const post = addressOf(data, root, placeOf(data, thread), thread.id)}
    {#if changed?.place === place}{@render refused()}{/if}
    <article class="decision" class:mending-card={question.state === 'mending'} data-decision={question.id} aria-label={`Decision: ${question.body}`}>
      {#if question.state === 'mending'}<p class="mending" role="status">Redoing this decision with {actorName(data, question.actor)}.</p>{#if thread.status.state === 'question_stale'}<p class="redone">Its premise also changed: it must be asked again.</p>{/if}{/if}
      {#if redoReason(question)}<p class="redone">Redo requested: {redoReason(question)}</p>{/if}
      {#if question.body_html}<div class="body-html" class:clamped={!bodies[question.id]}>{@html question.body_html}</div>{:else}<p class="prose ask">{question.body}</p>{/if}
      {#if question.body_html && question.body.length > 180}<button type="button" class="body-toggle" {disabled} aria-expanded={!!bodies[question.id]} onclick={() => bodies = { ...bodies, [question.id]: !bodies[question.id] }}>{bodies[question.id] ? 'Read less' : 'Read the whole decision'}</button>{/if}
      {#if question.grounds_html}<div class="grounds-html body-html" class:clamped={!bodies[`${question.id}-g`]}>{@html question.grounds_html}</div><button type="button" class="body-toggle" {disabled} aria-expanded={!!bodies[`${question.id}-g`]} onclick={() => bodies = { ...bodies, [`${question.id}-g`]: !bodies[`${question.id}-g`] }}>{bodies[`${question.id}-g`] ? 'Hide grounds' : 'Read grounds here'}</button>{/if}
      {#if question.evidence_present || (question.images?.length ?? 0)}<a class="grounds-note" href={`${post}?decision=${encodeURIComponent(question.id)}`} onclick={e => inside(e, () => { history.replaceState(history.state, '', `${post}?decision=${encodeURIComponent(question.id)}`); open(thread.id); void tick().then(() => document.querySelector(`[data-decision-target="${CSS.escape(question.id)}"]`)?.scrollIntoView({ block: 'start' })); })}>This decision has {question.evidence_present ? 'a static evidence page' : ''}{question.evidence_present && (question.images?.length ?? 0) ? ' and ' : ''}{question.images?.length ? `${question.images!.length} ${question.images!.length === 1 ? 'ground image' : 'ground images'}` : ''}: read them large in the conversation before you answer.</a>{/if}
      {#if question.state === 'mending'}
      <div class="options"><a class="answer" href={`${post}?decision=${encodeURIComponent(question.id)}`} onclick={e => inside(e, () => { history.replaceState(history.state, '', `${post}?decision=${encodeURIComponent(question.id)}`); open(thread.id); void tick().then(() => document.querySelector(`[data-decision-target="${CSS.escape(question.id)}"]`)?.scrollIntoView({ block: 'start' })); })}>Read grounds large ↗</a></div>
      {:else}
      <textarea class="opinion" aria-label="Your opinion (optional)" placeholder="Your opinion (optional). A choice sends it with your choice; alone it stays in the conversation." value={opinionOf(question)} oninput={e => writeOpinion(question, (e.target as HTMLTextAreaElement).value)} rows={2} {disabled}></textarea>
      <div class="options">{#each question.options as option}<button {disabled} onclick={() => void choose(question, option, place)}>{option}</button>{:else}<a class="answer" href={post} onclick={e => inside(e, () => open(thread.id))}>Answer in the conversation ↗</a>{/each}<button class="opinion-only" disabled={disabled || !opinionOf(question).trim()} onclick={() => void opinionOnly(question, place)}>Opinion only</button></div>
      {#if question.respondent === data.actor && !mendOpen[question.id]}<div class="mend"><button type="button" {disabled} onclick={() => mendOpen = { ...mendOpen, [question.id]: true }}>Redo this decision instead</button></div>
      {:else if mendOpen[question.id]}<form class="mend-form" onsubmit={e => { e.preventDefault(); void requestMend(question); }}><textarea class="opinion" aria-label="Why should this be redone?" rows={2} value={mendReasons[question.id] ?? ''} oninput={e => mendReasons = { ...mendReasons, [question.id]: (e.target as HTMLTextAreaElement).value }}></textarea><div class="options"><button type="submit" disabled={disabled || !(mendReasons[question.id] ?? '').trim()}>Ask to redo</button><button type="button" onclick={() => mendOpen = { ...mendOpen, [question.id]: false }}>Cancel</button></div></form>{/if}
      {/if}
      <p class="facts"><time datetime={question.recorded_at} title={new Date(question.recorded_at).toLocaleString()}>Waiting {waited(rootSince(question))}</time>{#if home && !repository}<span>Repository <a href={repositoryAddress(root, home)} onclick={e => inside(e, () => enter?.(home))}>{home}</a></span>{/if}<span>{goal ? 'Goal' : 'Board'} <a href={addressOf(data, root, keyOfTarget(data, board))} onclick={e => inside(e, () => visit(board))}>{goal?.title ?? parentTitle(data, thread.target)}</a></span><a class="grounds" href={`${post}?decision=${encodeURIComponent(question.id)}`} onclick={e => inside(e, () => { history.replaceState(history.state, '', `${post}?decision=${encodeURIComponent(question.id)}`); open(thread.id); void tick().then(() => document.querySelector(`[data-decision-target="${CSS.escape(question.id)}"]`)?.scrollIntoView({ block: 'start' })); })}>{question.grounds_html || question.evidence_present || (question.images?.length ?? 0) ? 'Read grounds large' : threadTitle(data, thread)} ↗</a></p>
    </article>
  {/each}
  {#if changed && changed.place >= cards.length}{@render refused()}{/if}
  {#each also as thread (thread.id)}
    <a class="also" data-also={thread.id} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{thread.status.label}</b><span>{threadTitle(data, thread)} ↗</span></a>
  {/each}
</section>

{#if owed.length}
  <section class="owed" aria-label="Messages waiting for a reply">
    <p class="head"><strong>Waiting for a reply</strong><span class="count">{owed.length}</span></p>
    {#each owed as { reply, thread } (reply.comment)}
      <a class="owed-message" data-owed={reply.comment} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}>
        <span class="prose">{reply.body}</span>
        <span class="facts">{actorName(data, reply.session)} · {threadTitle(data, thread)} · <time datetime={reply.recorded_at}>Waiting {waited(reply.recorded_at)}</time> ↗</span>
      </a>
    {/each}
  </section>
{/if}

<style>
  .decisions { padding: 4px 0 10px; border-bottom: 1px solid var(--line); font-size: var(--fs-body); }
  .head { display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 var(--g5); margin: 0; }
  strong { font-size: var(--fs-read); letter-spacing: .03em; }
  .none { color: var(--dim); }
  .decision { max-width: 720px; margin-top: 8px; padding: 10px 12px; border: 1px solid var(--line-strong); border-left: 6px solid var(--need); border-radius: var(--r-l); background: var(--surface); display: grid; gap: var(--g3); min-width: 0; }
  .ask { margin: 0; font-size: var(--fs-read); color: var(--fg); }
  .body-html { font-size: var(--fs-read); color: var(--fg); overflow-wrap: anywhere; }
  .body-html.clamped { max-height: 4.5em; overflow: hidden; }
  .body-html :global(p) { margin: 8px 0; }
  .body-html :global(table) { border-collapse: collapse; display: block; overflow-x: auto; }
  .body-toggle { font-size: var(--fs-ui); padding: 10px 12px; min-height: 44px; color: var(--fg); text-decoration: underline; box-shadow: inset 0 0 0 1px var(--line-strong); }
  .grounds-note { margin: 0; font-size: var(--fs-ui); color: var(--dim); }
  .mending-card { border-left-color: var(--line-strong); }
  .mending { margin: 0; font-size: var(--fs-ui); color: var(--fg-muted); font-weight: 600; }
  .redone { margin: 0; font-size: var(--fs-ui); color: var(--fg); }
  .mend button, .mend-form .options button { font-size: var(--fs-ui); padding: 6px 12px; min-height: var(--tap); color: var(--fg); text-decoration: underline; box-shadow: inset 0 0 0 1px var(--fg); }
  .mend-form { display: grid; gap: var(--g3); }
  .grounds-html :global(table) { border-collapse: collapse; display: block; overflow-x: auto; }
  .opinion { width: 100%; box-sizing: border-box; font: inherit; font-size: var(--fs-body); padding: 6px 10px; border: 1px solid var(--line-strong); border-radius: var(--r-m); background: var(--row); color: var(--fg); }
  .options { display: flex; flex-wrap: wrap; gap: var(--g3); min-width: 0; }
  .options button { text-align: left; font-size: var(--fs-body); padding: 6px 12px; color: var(--fg); text-decoration: none; box-shadow: inset 0 0 0 1px var(--fg); max-width: 100%; overflow-wrap: anywhere; }
  .answer { color: var(--fg); text-decoration: underline; }
  .facts { display: flex; flex-wrap: wrap; gap: 0 var(--g4); margin: 0; font-size: var(--fs-ui); color: var(--dim); min-width: 0; }
  time { color: var(--need); font-weight: 600; white-space: nowrap; display: inline-block; min-width: 8ch; }
  .changed { max-width: 720px; margin: 8px 0 0; padding: 6px 12px; border-left: 3px solid var(--need); background: var(--need-bg); color: var(--need); font-size: var(--fs-ui); }
  .also { display: flex; flex-wrap: wrap; gap: 0 var(--g4); max-width: 720px; margin-top: 6px; padding: 3px 0 3px 12px; border-left: 3px solid var(--need); text-decoration: none; overflow-wrap: anywhere; }
  .also b { color: var(--need); font-weight: 600; }
  .owed { padding: 10px 0; border-bottom: 1px solid var(--line); }
  .owed-message { display: grid; gap: var(--g3); max-width: 720px; margin-top: 8px; padding: 10px 12px; border-left: 3px solid var(--need); background: var(--row); text-decoration: none; overflow-wrap: anywhere; }
  @media (max-width: 650px), (pointer: coarse) { .options button { min-height: var(--tap); }.answer, .facts a, .changed a { display: inline-flex; align-items: center; min-height: var(--tap); }.facts { row-gap: 0; }.also { padding-top: 13px; padding-bottom: 13px; } }
</style>
