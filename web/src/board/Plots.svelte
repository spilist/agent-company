<script lang="ts">
  import ConditionList from './ConditionList.svelte';
  import { addressOf, placeOf, threadTitle, type Thread, type Whiteboard } from '../threads/threads.ts';
  import { areaGoals, boardOf, lastWords, type BoardState } from './board.ts';
  import { inside } from '../shared/basics.ts';
  let { data, root, open, zoom, repo }: { data: BoardState; root: string; open: (thread: string) => void; zoom: (key: string) => void; repo: string } = $props();
  const goal = (board: Whiteboard) => data.goals.find(g => `mission:${g.mission}` === board.key);
  const notes = (board: Whiteboard) => boardOf(data, board.key)?.threads ?? [];
  const wrong = (board: Whiteboard) => (data.conditions ?? []).filter(c => board.readings.includes(c.subject) && c.level !== 'ok');
  // The company draws its products above, with Products; here are the boards of the level being looked at.
  const shown = $derived(repo ? data.boards.list.filter(b => b.repository === repo) : data.boards.list.filter(b => !b.repository));
</script>

{#snippet note(thread: Thread)}{@const said = lastWords(data, thread)}<a class="note" class:attention={thread.status.needs_me} data-thread={thread.id} href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}><b>{threadTitle(data, thread)}</b>{#if said}<span>{said.line}</span>{/if}</a>{/snippet}
{#if repo}{#if data.repositories.find(r => r.slug === repo)?.checkout === false}<p class="line">This server has no checkout of {repo}: its areas and documents are not read.</p>{/if}{/if}
<div class="plots" aria-label="Whiteboards">
  {#each shown as board, index (board.key)}
    {#if board.kind === 'other'}
      {@const all = notes(board)}{@const need = all.filter(t => t.status.needs_me).length}
      <section class="other" data-board={board.key} data-kind={board.kind} aria-label={`${board.title} whiteboard`}>
        <details class="board-row"><summary><b><a href={addressOf(data, root, board.key)} onclick={e => inside(e, () => zoom(board.key))}>{board.title}</a></b><span>{all.length} {all.length === 1 ? 'conversation' : 'conversations'}{need ? ` · ${need} need you` : ''}</span></summary>
          <div class="notes">{#each all as thread (thread.id)}{@render note(thread)}{/each}</div></details>
      </section>
    {:else}<section class="plot" class:closed={goal(board)?.closed} data-board={board.key} data-kind={board.kind} aria-label={`${board.title} whiteboard`}>
      <h2>{#if board.kind === 'goal'}<span class="number" aria-hidden="true">{shown.slice(0, index + 1).filter(b => b.kind === 'goal').length}.</span>{/if}<a href={addressOf(data, root, board.key)} onclick={e => inside(e, () => zoom(board.key))}>{board.title}</a>{#if wrong(board).length}<span class="flag" role="img" aria-label="Needs attention" title={wrong(board).map(c => c.subject).join(', ')}>● {wrong(board).slice(0, 2).map(c => c.subject).join(', ')}{wrong(board).length > 2 ? ` +${wrong(board).length - 2}` : ''}</span>{/if}</h2>
      {#if board.kind === 'goal'}
        <ConditionList conditions={goal(board)?.work.flatMap(w => w.conditions) ?? []} />
      {/if}
      {#if board.kind === 'area'}
        {@const members = areaGoals(data, board)}
        <p class="line">{board.goals.length ? `Goals · ${members.open.length} open · ${members.closed.length} closed` : '0 goals'} · {board.readings.length} checks</p>
      {/if}
        <div class="notes">{#each notes(board) as thread (thread.id)}{@render note(thread)}{/each}</div>
    </section>{/if}
  {/each}
</div>
<style>
  .plots { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 480px), 1fr)); gap: var(--g9) var(--g6); align-items: start; padding: var(--g8) 0 var(--g5); }
  .plot { position: relative; border: 2px solid var(--line-strong); border-radius: var(--r-l); padding: var(--g5); min-width: 0; }
  @media (max-width: 650px) { .plots { grid-template-columns: minmax(0, 1fr); gap: var(--g5) 0; padding: var(--g5) 0 var(--g3); } .plot { min-height: 0; } }
  @media (min-width: 900px) and (max-width: 1600px) { .plots { grid-template-columns: repeat(auto-fill, minmax(min(100%, 540px), 1fr)); } .plot { min-height: 320px; } }
  @media (min-width: 1601px) { .plot { min-height: 320px; } }
  .other { grid-column: 1 / -1; min-width: 0; }
  .plots:has(> .other:only-child) { padding: 0; }
  .plot.closed { border-width: 1px; }
  h2 { display: table; position: relative; z-index: 1; max-width: var(--width-heading); margin: calc(-1 * var(--g5)) 0 var(--g3); padding: 0 var(--g2); background: var(--bg); font-size: var(--fs-read); font-weight: 700; line-height: 1.35; overflow-wrap: anywhere; }
  h2 a { color: inherit; text-decoration: underline; text-underline-offset: .15em; }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { h2 a:hover { text-decoration: underline; } }
  .number { margin-right: var(--space-number); }
  .flag { color: var(--need); }
  .flag { margin-left: var(--g2); }

  .line { margin: var(--g1) 0 0; color: var(--dim); font-size: var(--fs-ui); }
  .notes { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 180px), 1fr)); gap: var(--g3); margin-top: var(--g4); }
  .note { display: flex; flex-direction: column; gap: var(--g1); min-width: 0; min-height: var(--tap); padding: var(--g3); border: 1px solid var(--line-strong); background: var(--row); color: var(--fg); font-size: var(--fs-ui); text-decoration: none; }
  .note b, .note span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .note span { color: var(--dim); }
  .note.attention { border-color: var(--need); color: var(--need); }
</style>
