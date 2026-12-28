<script lang="ts">
  import { wikiAddress } from '../threads/wikiLinks.ts';
  import { firstLine } from '../shared/messageText.ts';
  import ConditionList from './ConditionList.svelte';
  import Conditions from './Conditions.svelte';
  import WhiteboardView from './Whiteboard.svelte';
  import { actorName, addressOf, repositoryAddress, type Whiteboard, type Draft } from '../threads/threads.ts';
  import { areaGoals, isSettled, boardOf, type Goal, type BoardState } from './board.ts';
  import { inside } from '../shared/basics.ts';
  import type { Outbox, SavedSubmission } from '../threads/outbox.ts';
  import { goalOutcomeLabel } from '../journal/outcome.ts';
  let { data, root, board, up, selected, open, outbox, connected, pending, busy }: { data: BoardState; root: string; board: Whiteboard; up: () => void; selected: string; open: (id: string) => void; outbox: Outbox; connected: boolean; pending: SavedSubmission | null; busy: boolean } = $props();
  const goal = $derived(data.goals.find(g => `mission:${g.mission}` === board.key));
  const above = $derived(data.scope ? '' : board.repository);
  const drawn = $derived(boardOf(data, board.key));
  const threadOf = (task: string) => data.threads.find(t => t.target.kind === 'task' && t.target.id === task);
  // What the goal's work last produced: its newest reports and the wiki pages its conversations published.
  const products = $derived.by(() => {
    const tasks = new Set(goal?.work.map(w => w.task));
    const reports = data.journal.tasks.filter(t => tasks.has(t.id)).flatMap(t => t.reports.map(r => ({ at: r.recorded_at, kind: 'Report' as const, title: t.revisions.at(-1)!.title, text: r.summary, thread: threadOf(t.id)?.id })));
    const pages = data.wiki.publications.filter(p => p.head && p.state === 'published' && board.threads.includes(p.thread)).map(p => ({ at: p.prepared_at, kind: 'Wiki' as const, title: p.title, text: p.status, id: p.id }));
    return [...reports, ...pages].sort((a, b) => b.at.localeCompare(a.at)).slice(0, 5);
  });
  const ago = (at: string) => new Date(at).toLocaleDateString([], { month: 'short', day: 'numeric' });
</script>

<section class="zoom" data-zoom={board.key} aria-label={`${board.title} zoomed in`}>
  <div class="crumb-head"><nav class="crumbs" aria-label="Breadcrumb"><a href={above ? repositoryAddress(root, above) : root} onclick={e => inside(e, up)}>{above || 'Company'}</a><span aria-hidden="true" class="sep">›</span></nav><h1>{board.title}</h1>{#if goal?.closed} <span class="outcome" data-goal-outcome>{goalOutcomeLabel(goal.outcome)}</span>{:else if goal?.awaiting_outcome} <span class="outcome" data-awaiting-outcome>Awaiting goal outcome</span>{/if}</div>
  {#snippet details()}
  {#if goal}
    {@const done = goal.work.filter(w => w.phase === 'accepted' || w.phase === 'cancelled')}
    {#snippet works(list: Goal['work'])}{#each list as work (work.task)}
      <div class="work" data-phase={work.phase}>
        <p class="doing"><button class="doing-open" onclick={() => { const t = threadOf(work.task); if (t) open(t.id); }}><b>{work.title}</b></button><span>{work.standing}{#if work.repository !== goal.repository}{` · in\u00a0${work.repository}`}{/if} · {threadOf(work.task)?.session ? `member ${actorName(data, threadOf(work.task)!.session)}` : 'no member assigned'} · judge {actorName(data, work.judge)}</span></p>
        <ConditionList conditions={work.conditions} />
      </div>
    {/each}{/snippet}
    {@render works(goal.work.filter(w => !done.includes(w)))}
    {#if done.length}<details><summary>{done.length} finished or cancelled</summary>{@render works(done)}</details>{/if}
    {#if products.length}
      <h2 class="secondary">Recent</h2>
      <ul class="products">{#each products as product (product.kind + product.at + product.title)}<li><time datetime={product.at}>{ago(product.at)}</time> <b>{product.kind}</b> {#if product.kind === 'Wiki'}<a data-sveltekit-reload data-reader href={wikiAddress(root, product.id)}>{product.title}</a>{:else if product.thread}<a href={addressOf(data, root, board.key, product.thread)} onclick={e => inside(e, () => open(product.thread!))}>{product.title}</a>{:else}{product.title}{/if}<span title={product.text}>{firstLine(product.text)}</span></li>{/each}</ul>
    {/if}
    {#if data.wiki.owed.some(o => board.threads.includes(o.thread))}
      <h2>Wiki owed</h2>
      <ul class="products">{#each data.wiki.owed.filter(o => board.threads.includes(o.thread)) as item}<li><a href={addressOf(data, root, board.key, item.thread)} onclick={e => inside(e, () => open(item.thread))}>{item.label}</a></li>{/each}</ul>
    {/if}
  {/if}
  {#if board.kind === 'area'}
    {@const members = areaGoals(data, board)}
    {#snippet links(goals: Goal[])}
      <ul class="products">{#each goals as item (item.mission)}<li><a class="goal-link" href={addressOf(data, root, `mission:${item.mission}`)}>{item.title}</a>{#if item.closed}<span class="outcome">{goalOutcomeLabel(item.outcome)}</span>{/if}</li>{/each}</ul>
    {/snippet}
    {#if !board.goals.length}<p class="muted">No goal names this area yet.</p>{/if}
    {#if members.open.length}<h2 class="secondary">Open goals</h2>{@render links(members.open)}{/if}
    {@const pendingReview = members.closed.filter(g => !isSettled(g))}
    {@const archived = members.closed.filter(isSettled)}
    {#if pendingReview.length}<h2 class="secondary">Closed goals with open questions</h2>{@render links(pendingReview)}{/if}
    {#if archived.length}<details><summary>Closed goals ({archived.length})</summary>{@render links(archived)}</details>{/if}
    {#if board.readings.length}<h2 class="secondary">Standing checks</h2><Conditions {data} subjects={board.readings} />{/if}
  {/if}
  {#if drawn?.threads.length}<h2 class="conversations-heading">Conversations</h2>{/if}
  {/snippet}
  {#if drawn}<div class="canvas"><WhiteboardView {details} {data} board={drawn} {selected} {open} {outbox} {connected} {pending} {busy} /></div>{:else}{@render details()}{/if}
</section>

<style>
  .zoom { padding: var(--g1) 0 var(--g9); width: 100%; }
  .crumb-head { display: flex; align-items: baseline; flex-wrap: wrap; gap: 0 var(--g3); margin: var(--g1) 0 var(--g3); }
  .crumbs { display: flex; align-items: baseline; gap: 0 var(--g3); }
  .crumbs a { font-size: var(--fs-title); line-height: 1.3; font-weight: 700; color: inherit; text-decoration: underline; text-underline-offset: .12em; }
  .crumbs .sep { font-size: var(--fs-title); line-height: 1.3; color: var(--dim); }
  h1 { margin: 0; font-size: var(--fs-title); line-height: 1.3; overflow-wrap: anywhere; }
  h2 { margin: var(--g8) 0 var(--g2); font-size: var(--fs-read); letter-spacing: .03em; border-bottom: 1px solid var(--line); padding-bottom: var(--g0); }
  h2.secondary { margin-top: var(--g5); font-size: var(--fs-ui); color: var(--dim); border-bottom: none; padding-bottom: 0; }
  h2.conversations-heading { font-size: var(--fs-read); font-weight: 600; border-bottom: none; padding-bottom: 0; }
  .work { margin: var(--g5) 0; }
  .doing { display: flex; flex-wrap: wrap; gap: 0 var(--g4); align-items: baseline; margin: 0 0 var(--g0); }
  .doing > span:last-child { flex-basis: 100%; color: var(--dim); font-size: var(--fs-ui); overflow-wrap: anywhere; }
  .doing-open { flex: 1 1 0; min-width: 0; background: none; padding: 0; text-align: left; font-weight: 700; text-decoration: underline; overflow-wrap: anywhere; }
  .products { list-style: none; margin: 0; padding: 0; display: grid; gap: var(--g1); }
  .products li { overflow-wrap: anywhere; min-width: 0; }
  .products span { display: block; color: var(--dim); font-size: var(--fs-ui); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .goal-link { display: flex; align-items: center; min-height: var(--tap); }
  .outcome { margin-left: var(--g2); color: var(--dim); font-size: var(--fs-ui); font-weight: 400; }
  summary { cursor: pointer; line-height: var(--tap); }
  .canvas { padding: var(--g2) 0; }
</style>
