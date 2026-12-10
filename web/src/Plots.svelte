<script lang="ts">
  import Squares from './Squares.svelte';
  import { addressOf, repositoryAddress, placeOf, threadTitle, type ImageRef, type Outbox, type Whiteboard, type Workspace } from './workspace.ts';
  let { data, root, open, zoom, enter, company, repo }: { data: Workspace; root: string; open: (thread: string) => void; zoom: (key: string) => void; enter: (slug: string) => void; company: () => void; repo: string; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string> } = $props();
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const goal = (board: Whiteboard) => data.goals.find(g => `mission:${g.mission}` === board.key);
  const notes = (board: Whiteboard) => board.threads.flatMap(id => data.threads.filter(t => t.id === id));
  const squares = (board: Whiteboard) => goal(board)?.work.flatMap(w => w.conditions.map(c => c.square)) ?? [];
  const wrong = (board: Whiteboard) => (data.conditions ?? []).filter(c => board.readings.includes(c.subject) && c.level !== 'ok');
  const attention = (board: Whiteboard) => notes(board).filter(t => t.status.needs_me);
  const shown = $derived(repo ? data.boards.list.filter(b => b.repository === repo) : data.boards.list.filter(b => !b.repository));
  const places = (slug: string) => data.boards.list.filter(b => b.repository === slug);
  const openGoals = (slug: string) => data.goals.filter(g => g.repository === slug && !g.closed);
  const carried = (slug: string) => places(slug).flatMap(notes);
  const needing = (slug: string) => carried(slug).filter(t => t.status.needs_me).length + (data.decisions ?? []).filter(d => d.repository === slug).length;
</script>

{#if repo}<p class="up"><a href={root} onclick={e => inside(e, company)}>← Company</a></p><h1>{repo}</h1>{#if data.repositories.find(r => r.slug === repo)?.checkout === false}<p class="line">This server has no checkout of {repo}: its areas and documents are not read.</p>{/if}{/if}
<div class="plots" aria-label="Whiteboards">
  {#if !repo}
    {#each data.repositories as repository (repository.slug)}
      <section class="plot repository" data-repository={repository.slug} aria-label={`${repository.slug} repository`}>
        <h2><a href={repositoryAddress(root, repository.slug)} onclick={e => inside(e, () => enter(repository.slug))}>{repository.slug}</a>{#if needing(repository.slug)}<span class="flag" role="img" aria-label={`${needing(repository.slug)} need you`}>● {needing(repository.slug)}</span>{/if}</h2>
        <p class="line">{openGoals(repository.slug).length} open {openGoals(repository.slug).length === 1 ? 'goal' : 'goals'} · {carried(repository.slug).length} {carried(repository.slug).length === 1 ? 'conversation' : 'conversations'}{#if repository.areas.length}{' · '}{repository.areas.length} areas{/if}</p>
        {#if !repository.checkout}<p class="line">No checkout on this server.</p>{/if}
      </section>
    {/each}
  {/if}
  {#each shown as board, index (board.key)}
    <section class="plot" class:closed={goal(board)?.closed} data-board={board.key} data-kind={board.kind} aria-label={`${board.title} whiteboard`}>
      <h2>{#if board.kind === 'goal'}<span class="number" aria-hidden="true">{shown.slice(0, index + 1).filter(b => b.kind === 'goal').length}.</span>{/if}<a href={addressOf(data, root, board.key)} onclick={e => inside(e, () => zoom(board.key))}>{board.title}</a>{#if wrong(board).length}<span class="flag" role="img" aria-label="Needs attention">● {wrong(board).length}</span>{/if}</h2>
      <p class="line">{notes(board).length} {notes(board).length === 1 ? 'conversation' : 'conversations'}{#if board.kind === 'area'} · {board.goals.length} {board.goals.length === 1 ? 'goal' : 'goals'} · {board.readings.length} checks{/if}</p>
      {#if board.kind !== 'area'}<a class="write" href={addressOf(data, root, board.key)} onclick={e => inside(e, () => zoom(board.key))}>Open board to write ↗</a>{/if}
      {#if board.kind === 'goal'}<p class="squares"><Squares squares={squares(board)} /> <strong>{squares(board).filter(s => s === 'met').length}/{squares(board).length}</strong></p>{/if}
      {#if attention(board).length}<ul class="attention" aria-label="Needs you">{#each attention(board) as thread (thread.id)}<li><a data-thread={thread.id} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}>● {threadTitle(data, thread)}</a></li>{/each}</ul>{/if}
      {#if wrong(board).length}<p class="alert">{wrong(board).map(c => c.subject).join(', ')}</p>{/if}
    </section>
  {/each}
</div>

<style>
  .plots { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 480px), 1fr)); gap: 22px 14px; align-items: start; padding: 20px 0 12px; }
  .plot { position: relative; border: 2px solid var(--line-strong); border-radius: var(--r-l); padding: 12px; min-width: 0; min-height: 320px; }
  @media (min-width: 900px) and (max-width: 1600px) { .plots { grid-template-columns: repeat(auto-fill, minmax(min(100%, 540px), 1fr)); } }
  .plot.closed { border-width: 1px; }
  h2 { display: table; max-width: calc(100% - 20px); margin: -24px 0 8px; padding: 0 6px; background: var(--bg); font-size: var(--fs-read); font-weight: 700; line-height: 1.35; overflow-wrap: anywhere; }
  h2 a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
  h2 a:hover { text-decoration: underline; }
  .number { margin-right: .3em; }
  .flag, .alert, .attention a { color: var(--need); }
  .flag { margin-left: 6px; }
  .up { margin: 6px 0; }
  h1 { margin: 4px 0 8px; font-size: var(--fs-title); line-height: 1.3; overflow-wrap: anywhere; }
  .squares { display: flex; align-items: center; gap: 8px; margin: 6px 0; font-size: var(--fs-ui); }
  .line { margin: 4px 0 0; color: var(--dim); font-size: var(--fs-ui); }
  .write { display: inline-flex; align-items: center; min-height: var(--tap); font-size: var(--fs-ui); }
  .attention { list-style: none; margin: 10px 0; padding: 0; font-size: var(--fs-ui); }
  .attention li { margin: 4px 0; overflow-wrap: anywhere; }
  .alert { margin: 6px 0; font-size: var(--fs-ui); }
</style>
