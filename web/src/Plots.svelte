<script lang="ts">
  import Squares from './Squares.svelte';
  import Composer from './Composer.svelte';
  import { written } from './input-status.ts';
  import { addressOf, repositoryAddress, repositoryOf, contextOf, lastWords, stamp, placeOf, targetKey, targetOf, threadTitle, type ImageRef, type Outbox, type Whiteboard, type Workspace } from './workspace.ts';
  let { data, root, open, zoom, enter, company, repo, outbox, upload, loadImage }: { data: Workspace; root: string; open: (thread: string) => void; zoom: (key: string) => void; enter: (slug: string) => void; company: () => void; repo: string; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string> } = $props();
  let composing = $state('');
  const kept = (thread: string) => outbox.items.filter(item => item.command.thread === thread).length;
  function note(board: Whiteboard) { if (!holding(board)) composing = composing === board.key ? '' : board.key; if (!matchMedia('(pointer: coarse)').matches) requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>(`[data-board="${CSS.escape(board.key)}"] textarea[aria-label="New post-it"]`)?.focus()); }
  const context = (board: Whiteboard) => `board.${targetKey(targetOf(board)!)}`;
  // The input stays open while the board holds something written, so a written message is never hidden.
  const holding = (board: Whiteboard) => outbox.items.some(item => contextOf(item.command) === context(board));
  const drafting = (board: Whiteboard) => composing === board.key || holding(board);
  const inside = (e: MouseEvent, go: () => void) => { if (e.metaKey || e.ctrlKey || e.shiftKey || e.button) return; e.preventDefault(); go(); };
  const goal = (board: Whiteboard) => data.goals.find(g => `mission:${g.mission}` === board.key);
  const notes = (board: Whiteboard) => board.threads.flatMap(id => data.threads.filter(t => t.id === id));
  const squares = (board: Whiteboard) => goal(board)?.work.flatMap(w => w.conditions.map(c => c.square)) ?? [];
  const checks = (board: Whiteboard) => (data.conditions ?? []).filter(c => board.readings.includes(c.subject));
  const wrong = (board: Whiteboard) => checks(board).filter(c => c.level !== 'ok');
  const needs = (board: Whiteboard) => notes(board).some(t => t.status.needs_me);
  const area = $derived(data.boards.no_area);
  // The company shows one rectangle for each repository and the board of everything else; a repository shows its own boards.
  const shown = $derived(repo ? data.boards.list.filter(b => b.repository === repo) : data.boards.list.filter(b => !b.repository));
  const places = (slug: string) => data.boards.list.filter(b => b.repository === slug);
  const open_goals = (slug: string) => data.goals.filter(g => g.repository === slug && !g.closed);
  const carried = (slug: string) => places(slug).flatMap(notes);
  const needing = (slug: string) => carried(slug).filter(t => t.status.needs_me).length + (data.decisions ?? []).filter(d => d.repository === slug).length;
</script>

{#if repo}<p class="up"><a href={root} onclick={e => inside(e, company)}>← Company</a></p><h1>{repo}</h1>{#if data.repositories.find(r => r.slug === repo)?.checkout === false}<p class="line">This server has no checkout of {repo}: its areas and documents are not read.</p>{/if}{/if}
<div class="plots" aria-label="Whiteboards">
  {#if !repo}
    {#each data.repositories as repository (repository.slug)}
      <section class="plot repository" data-repository={repository.slug} aria-label={`${repository.slug} repository`}>
        <h2><a href={repositoryAddress(root, repository.slug)} onclick={e => inside(e, () => enter(repository.slug))}>{repository.slug}</a>{#if needing(repository.slug)}<span class="flag need" role="img" aria-label={`${needing(repository.slug)} need you`}>●</span>{/if}</h2>
        <p class="line">{open_goals(repository.slug).length} open {open_goals(repository.slug).length === 1 ? 'goal' : 'goals'} · {carried(repository.slug).length} {carried(repository.slug).length === 1 ? 'conversation' : 'conversations'}{#if repository.areas.length}{' · '}{repository.areas.length} areas{/if}</p>
        <ul class="lines">{#each open_goals(repository.slug).slice(0, 4) as goal (goal.mission)}<li><a href={addressOf(data, root, `mission:${goal.mission}`)} onclick={e => inside(e, () => zoom(`mission:${goal.mission}`))}>{goal.title}</a></li>{/each}</ul>
        {#if !repository.checkout}<p class="line">No checkout on this server.</p>{/if}
      </section>
    {/each}
  {/if}
  {#each shown as board (board.key)}
    <section class="plot" class:closed={goal(board)?.closed} data-board={board.key} data-kind={board.kind} aria-label={`${board.title} whiteboard`}>
      <h2><a href={addressOf(data, root, board.key)} onclick={e => inside(e, () => zoom(board.key))}>{board.title}</a>{#if wrong(board).length}<span class="flag" role="img" aria-label="Needs attention">▲</span>{/if}</h2>
      {#if board.kind === 'goal'}<p class="squares"><Squares squares={squares(board)} /></p>{/if}
      {#if board.kind === 'area'}
        {#if board.goals.length}<ul class="lines">{#each board.goals as id (id)}<li>{data.goals.find(g => g.mission === id)?.title}</li>{/each}</ul>{/if}
        {#if board.readings.length}<p class="line">{#if wrong(board).length}<b>▲ {wrong(board).length} of {board.readings.length} checks: {wrong(board).map(c => c.subject).join(', ')}</b>{:else}{board.readings.length} checks, none needs attention{/if}</p>{/if}
        {#if !board.goals.length && !board.readings.length}<p class="line">No goal names this area yet.</p>{/if}
      {/if}
      {#if targetOf(board)}
        <button class="add" aria-label={`New post-it on ${board.title}`} aria-expanded={drafting(board)} onclick={() => note(board)}>＋ New post-it</button>
        {#if drafting(board)}<div class="new-note"><Composer context={context(board)} thread={null} target={targetOf(board)!} {outbox} {upload} {loadImage} label="New post-it" placeholder={`A new post-it on ${board.title}…`} wrote={() => composing = ''} /></div>{/if}
      {/if}
      {#if board.kind !== 'area'}
        <ul class="notes" aria-label="Conversations">
          {#each notes(board) as thread (thread.id)}
            <li><a class="note" class:needs={thread.status.needs_me} data-thread={thread.id} aria-label={`Open conversation: ${threadTitle(data, thread)}`} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}>{#if thread.status.needs_me}<span aria-hidden="true">● </span>{/if}<span class="t">{threadTitle(data, thread)}</span>{#if lastWords(data, thread)}{@const said = lastWords(data, thread)!}<span class="last">{said.who} · {stamp(said.at)}: {said.line}</span>{/if}<span class="kept-slot">{#if kept(thread.id)}<span class="kept">{kept(thread.id)} {written.toLowerCase()}</span>{/if}</span></a></li>
          {:else}<li class="line">No conversation yet.</li>{/each}
        </ul>
      {/if}
      {#if board.kind === 'other'}<p class="line">{area.threads} of {data.threads.length} conversations and {area.goals} of {data.goals.length} goals have no area yet.</p>{/if}
    </section>
  {/each}
</div>

<style>
  .plots { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 480px), 1fr)); gap: 22px 14px; align-items: start; padding: 20px 0 12px; }
  .plot { position: relative; border: 2px solid var(--line-strong); border-radius: var(--r-l); padding: 10px; min-width: 0; min-height: 280px; }
  .plot.closed { border-width: 1px; }
  h2 { display: table; max-width: calc(100% - 20px); margin: -22px 0 8px; padding: 0 6px; background: var(--bg); font-size: var(--fs-read); font-weight: 700; line-height: 1.35; overflow-wrap: anywhere; }
  h2 a { color: inherit; text-decoration: none; }
  h2 a:hover { text-decoration: underline; }
  .flag { margin-left: 6px; color: var(--err); }.flag.need { color: var(--need); }
  .up { margin: 6px 0; }
  h1 { margin: 4px 0 8px; font-size: var(--fs-title); line-height: 1.3; overflow-wrap: anywhere; }
  .squares { margin: 0 0 6px; }
  .notes, .lines { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 190px), 1fr)); gap: 6px; }
  .lines { grid-template-columns: 1fr; gap: 2px; font-size: var(--fs-ui); }
  .note { display: block; overflow: hidden; overflow-wrap: anywhere; min-height: 44px; padding: 4px 6px; border: 1px solid var(--line-strong); border-radius: 1px; background: var(--surface); box-shadow: 2px 3px 4px oklch(0 0 0 / .2); color: inherit; font-size: var(--fs-ui); line-height: 1.35; text-decoration: none; }
  .kept-slot { display: block; height: 1.35em; }
  .note:hover { text-decoration: underline; }
  .t { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .last { display: block; margin-top: 2px; color: var(--dim); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .note.needs { border-left: 4px solid var(--need); font-weight: 700; }
  .add { margin: 4px 0 8px; font-size: var(--fs-ui); text-decoration: underline; background: none; padding: 2px 0; }
  .new-note { margin-top: 6px; }
  .line { margin: 4px 0 0; color: var(--dim); font-size: var(--fs-ui); grid-column: 1 / -1; }
  .line b { color: var(--err); }
  @media (max-width: 650px), (pointer: coarse) { .note, .add { min-height: var(--tap); } }
</style>
