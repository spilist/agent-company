<script lang="ts">
  import { onMount } from 'svelte';
  import InputStatus from './InputStatus.svelte';
  import { actorName, attention, needsAttention, isFrameCurrent, latestFrame, threadTitle, type Board, type Depth, type SavedSubmission, type Workspace } from './workspace.ts';
  let { data, board, depth, selected, open, compose, connected, pending, busy }: { data: Workspace; connected: boolean; pending: SavedSubmission | null; busy: boolean; board: Board; depth: Depth; selected: string; open: (id: string) => void; compose: (board: Board) => void } = $props();
  let positions = $state<Record<string, { x: number; y: number }>>({});
  let loaded = $state(false);
  let moved = false;
  let drag: { id: string; x: number; y: number; startX: number; startY: number } | null = null;
  const height = $derived(Math.max(240, ...board.threads.map((t, i) => (positions[t.id]?.y ?? Math.floor(i / 2) * 234) + 224)));
  onMount(() => {
    try { positions = JSON.parse(localStorage.getItem(`ac.board.${board.key}`) ?? '{}'); } catch { /* @recovery Layout is disposable; sources stay on the board. */ }
    loaded = true;
  });
  $effect(() => { if (loaded) localStorage.setItem(`ac.board.${board.key}`, JSON.stringify(positions)); });
  function begin(event: PointerEvent, id: string, index: number) {
    if (depth === 'overview' || innerWidth < 650) return;
    event.preventDefault();
    moved = false;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    drag = { id, x: event.clientX, y: event.clientY, startX: positions[id]?.x ?? (index % 2) * 246, startY: positions[id]?.y ?? Math.floor(index / 2) * 234 };
  }
  function move(event: PointerEvent) {
    if (!drag) return;
    moved = moved || Math.abs(event.clientX - drag.x) + Math.abs(event.clientY - drag.y) > 4;
    positions[drag.id] = { x: Math.max(0, Math.min(262, drag.startX + event.clientX - drag.x)), y: Math.max(0, Math.min(5000, drag.startY + event.clientY - drag.y)) };
  }
</script>

<section class="board" class:overview={depth === 'overview'} aria-label={`${board.title} whiteboard`} data-board={board.key}>
  <div class="board-heading"><div><span class="kind">{board.target.kind === 'main' ? 'COMPANY' : board.target.kind === 'mission' ? 'GOAL' : board.target.kind.toUpperCase()}</span><h2>{board.title}</h2></div><button class="add" aria-label={`Start a conversation on ${board.title}`} onclick={() => compose(board)}>＋</button></div>
  <div class="board-line"><span>{board.threads.length} {board.threads.length === 1 ? 'conversation' : 'conversations'}</span><span>A shared place to think</span></div>
  <div class="notes" style:height={depth === 'overview' ? 'auto' : `${height}px`}>
    {#each board.threads as thread, index (thread.id)}
      {@const frame = latestFrame(data, thread)}
      {@const current = frame && isFrameCurrent(data, thread, frame)}
      {@const status = attention(data, thread)}
      {@const sharedQuestion = data.questions.find(q => q.thread === thread.id && !q.answer && !q.superseded_by && q.affects.length)}
      <article class="note" class:chosen={selected === thread.id} class:needs-attention={needsAttention(data, thread)} data-thread={thread.id} data-kind={board.target.kind} style:left={`${positions[thread.id]?.x ?? (index % 2) * 246}px`} style:top={`${positions[thread.id]?.y ?? Math.floor(index / 2) * 234}px`}>
        <div class="note-top"><span class="status">{board.target.kind === 'task' && (data.comments.some(c => c.thread === thread.id && c.actor === 'commander') || (pending?.actor === data.actor && pending.input.command.operation === 'comment' && pending.input.command.thread === thread.id)) && ['Complete', 'Cancelled', 'Ready for pickup', 'In progress', 'Waiting on a condition', 'Needs consumer assessment'].includes(status) ? `Work · ${status}` : status}</span>{#if depth !== 'overview'}<button class="grip" aria-label={`Move ${threadTitle(data, thread)}`} onpointerdown={e => begin(e, thread.id, index)} onpointermove={move} onpointerup={() => drag = null} onpointercancel={() => drag = null} onclick={() => { if (moved) { moved = false; return; } positions[thread.id] = { x: (positions[thread.id]?.x ?? (index % 2) * 246) === 0 ? 246 : 0, y: positions[thread.id]?.y ?? Math.floor(index / 2) * 234 }; }}>⠿</button>{/if}</div>
        <button class="note-content" aria-label={`Open conversation: ${threadTitle(data, thread)}`} aria-pressed={selected === thread.id} onclick={() => open(thread.id)}>
          <h3>{threadTitle(data, thread)}</h3>
          <InputStatus {data} {thread} {connected} {pending} {busy} />
          {#if sharedQuestion}<p class="affected">Shared choice · {sharedQuestion.affects.length} affected · inspect ↗</p>{/if}
          {#if depth !== 'overview'}
            <p class="summary">{frame ? frame.summary : data.comments.filter(c => c.thread === thread.id).at(-1)?.body || 'Work is linked here. Continue the conversation in this space.'}</p>
            {#if frame}<p class="next"><span>{current ? 'NEXT' : 'EARLIER INTERPRETATION'}</span> {frame.next}</p>{/if}
          {/if}
          <div class="note-foot"><span>{actorName(data, thread.session)}</span><span>{thread.coverage.count} ↗</span></div>
        </button>
      </article>
    {/each}
    {#if !board.threads.length}<button class="empty-board" onclick={() => compose(board)}><span class="empty-mark">“</span><strong>{board.key === 'main' ? 'It starts with a conversation.' : 'There is room for a new thought.'}</strong><span>{board.key === 'main' ? 'Tell main what you want to make possible.' : 'Ask, clarify, or bring something to this board.'}</span><span class="empty-action">Write a message ↗</span></button>{/if}
  </div>
</section>

<style>
  .board { width: 558px; max-width: 100%; flex: 0 0 auto; padding: 20px 20px 12px; border: 1px solid #d5d9cf; border-radius: 8px; background: #fafaf5c9; box-shadow: 0 1px 0 #fff inset; }
  .board-heading { display: flex; gap: 16px; justify-content: space-between; align-items: center; }
  .kind { font-size: 9px; letter-spacing: .14em; color: #7b8175; font-weight: 700; }
  h2 { margin: 5px 0 0; font-size: 16px; font-weight: 650; line-height: 1.4; overflow-wrap: anywhere; }
  .add { font-size: 20px; background: none; border: 0; padding: 5px 8px; }
  .board-line { margin: 14px 0 18px; padding-bottom: 12px; border-bottom: 1px solid #dce0d6; display: flex; justify-content: space-between; gap: 10px; color: #8b9084; font-size: 10px; }
  .notes { position: relative; }
  .note { position: absolute; width: 238px; height: 216px; padding: 12px 15px 10px; background: #f8e7b4; box-shadow: 1px 3px 5px #3f3b2520; border: 1px solid #d6c99a55; border-radius: 2px 2px 12px 2px; overflow: hidden; }
  .note[data-kind='mission'] { background: #dfebcf; }.note[data-kind='document'] { background: #e7def1; }.note[data-kind='session'] { background: #f4dfd2; }.note[data-kind='task'] { background: #dce8ec; }
  .chosen { outline: 2px solid #46664b; outline-offset: 3px; }
  .note-top { display: flex; justify-content: space-between; align-items: center; height: 22px; }
  .status { color: #796a37; font-size: 9px; letter-spacing: .025em; }.needs-attention .status { color: #8c3e25; font-weight: 750; }
  .grip { border: 0; background: transparent; padding: 2px 4px; color: #8b8166; cursor: grab; touch-action: none; }
  .note-content { display: flex; flex-direction: column; width: 100%; height: calc(100% - 22px); overflow: auto; padding: 0; background: transparent; border: 0; text-align: left; border-radius: 0; color: #343d30; }
  .note-content:hover { background: transparent; }
  h3 { flex-shrink: 0; margin: 7px 0 8px; font-size: 15px; line-height: 1.4; font-weight: 650; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }
  .summary { margin: 0; font-size: 11px; line-height: 1.6; color: #66664e; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }
  .affected { margin: 0 0 5px; font-size: 9px; color: #85652d; }
  .next { margin: 10px 0 0; font-size: 10px; color: #696c52; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }.next span { font-size: 8px; letter-spacing: .04em; font-weight: 700; }
  .note-foot { display: flex; width: 100%; justify-content: space-between; gap: 10px; margin-top: auto; padding-top: 8px; font-size: 9px; color: #7a7b62; }.note-foot span:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .empty-board { width: 100%; min-height: 210px; border: 1px dashed #cbd3c3; background: #fffdf566; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: 20px; color: #7c8475; font-size: 12px; }.empty-board strong { color: #53634e; font-weight: 500; }.empty-mark { font: 40px Georgia, serif; height: 28px; color: #a8b09a; }.empty-action { margin-top: 10px; font-size: 10px; color: #4c6c4c; }
  .overview { width: 340px; }.overview .notes { display: grid; gap: 12px; padding-bottom: 8px; }.overview .note { position: static; width: 100%; min-height: 160px; height: auto; }.overview .note-content { height: auto; overflow: visible; }.overview h3 { font-size: 13px; margin: 3px 0; }.overview .board-line span:last-child { display: none; }
  @media (max-width: 650px) { .board { width: 100%; padding: 16px; }.notes { display: grid; gap: 16px; height: auto !important; padding-bottom: 8px; }.note { position: static; width: 100%; height: 212px; }.grip { display: none; }.board-line span:last-child { display: none; }.overview .note { min-height: 160px; height: auto; } }
</style>
