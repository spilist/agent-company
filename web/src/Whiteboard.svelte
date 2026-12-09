<script lang="ts">
  import { onMount } from 'svelte';
  import InputStatus from './InputStatus.svelte';
  import Composer from './Composer.svelte';
  import { inputStatus, written } from './input-status.ts';
  import { actorName, contextOf, frameOf, threadTitle, type Board, type Depth, type ImageRef, type Outbox, type SavedSubmission, type Workspace } from './workspace.ts';
  let { data, board, depth, selected, open, compose, outbox, upload, loadImage, connected, pending, busy }: { data: Workspace; connected: boolean; pending: SavedSubmission | null; busy: boolean; board: Board; depth: Depth; selected: string; open: (id: string) => void; compose: (board: Board) => void; outbox: Outbox; upload: (file: File) => Promise<ImageRef>; loadImage: (id: string) => Promise<string> } = $props();
  let positions = $state<Record<string, { x: number; y: number }>>({});
  let loaded = $state(false);
  let composing = $state(false);
  let moved = false;
  const context = $derived(`board.${board.key}`);
  const kept = (thread: string) => outbox.items.filter(item => item.command.thread === thread).length;
  const holding = $derived(outbox.items.some(item => contextOf(item.command) === context));
  const drafting = $derived(composing || holding);
  // The input stays open while the board holds something written; the button then leads to it.
  function startNote() { composing = holding || !drafting; compose(board); if (composing) requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>(`[data-board="${CSS.escape(board.key)}"] textarea[aria-label="New post-it"]`)?.focus()); }
  let drag: { id: string; x: number; y: number; startX: number; startY: number } | null = null;
  const layout = $derived.by(() => {
    const placed: Record<string, { x: number; y: number; height: number }> = {};
    const occupied: { x: number; y: number; height: number }[] = [];
    for (const thread of board.threads) {
      const saved = positions[thread.id];
      if (saved) { const item = { x: saved.x, y: saved.y, height: 216 }; placed[thread.id] = item; occupied.push(item); }
    }
    for (const [index, thread] of board.threads.entries()) {
      if (placed[thread.id]) continue;
      const status = inputStatus(data, thread);
      const local = pending?.actor === data.actor && pending.input.command.operation === 'comment' && pending.input.command.thread === thread.id;
      const recent = data.comments.filter(c => c.thread === thread.id).at(-1);
      const title = threadTitle(data, thread);
      const hasDetail = !!thread.interpretation || (!!recent && (recent.body.trim().replace(/\s+/g, ' ') !== title || Array.from(title).length > 24));
      const height = local || kept(thread.id) || (status?.label.length ?? 0) > 44 || hasDetail ? 216 : 140;
      const x = (index % 2) * 246; let y = 0;
      while (true) {
        const collisions = occupied.filter(other => x < other.x + 238 && x + 238 > other.x && y < other.y + other.height && y + height > other.y);
        if (!collisions.length) break;
        y = Math.max(...collisions.map(other => other.y + other.height + 12));
      }
      const item = { x, y, height }; placed[thread.id] = item; occupied.push(item);
    }
    return placed;
  });
  const height = $derived(Math.max(140, ...Object.values(layout).map(item => item.y + item.height + 8)));
  onMount(() => {
    try { positions = JSON.parse(localStorage.getItem(`ac.board.${board.key}`) ?? '{}'); } catch { /* @recovery Layout is disposable; sources stay on the board. */ }
    composing = !!localStorage.getItem(`ac.compose.${context}`);
    loaded = true;
  });
  $effect(() => { if (loaded) localStorage.setItem(`ac.board.${board.key}`, JSON.stringify(positions)); });
  function begin(event: PointerEvent, id: string, index: number) {
    if (depth === 'overview' || innerWidth < 650) return;
    event.preventDefault();
    moved = false;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    drag = { id, x: event.clientX, y: event.clientY, startX: layout[id]?.x ?? (index % 2) * 246, startY: layout[id]?.y ?? 0 };
  }
  function move(event: PointerEvent) {
    if (!drag) return;
    moved = moved || Math.abs(event.clientX - drag.x) + Math.abs(event.clientY - drag.y) > 4;
    positions[drag.id] = { x: Math.max(0, Math.min(262, drag.startX + event.clientX - drag.x)), y: Math.max(0, Math.min(5000, drag.startY + event.clientY - drag.y)) };
  }
</script>

<section class="board" class:overview={depth === 'overview'} aria-label={`${board.title} whiteboard`} data-board={board.key}>
  <div class="board-heading"><div><span class="kind">{board.target.kind === 'main' ? 'COMPANY' : board.target.kind === 'mission' ? 'GOAL' : board.target.kind.toUpperCase()}</span><h2>{board.title}</h2></div><button class="add" aria-label={`New post-it on ${board.title}`} aria-expanded={drafting} onclick={startNote}>＋ New post-it</button></div>
  <div class="board-line"><span>{board.threads.length} {board.threads.length === 1 ? 'conversation' : 'conversations'}</span></div>
  {#if drafting}<div class="new-note"><Composer {context} thread={null} target={board.target} {outbox} {upload} {loadImage} label="New post-it" placeholder={`A new post-it on ${board.title}…`} wrote={() => composing = false} /></div>{/if}
  <div class="notes" style:height={depth === 'overview' ? 'auto' : `${height}px`}>
    {#each board.threads as thread, index (thread.id)}
      {@const frame = frameOf(data, thread)}
      {@const title = threadTitle(data, thread)}
      {@const messages = data.comments.filter(c => c.thread === thread.id)}
      {@const recent = messages.at(-1)}
      {@const normalized = recent?.body.trim().replace(/\s+/g, ' ') ?? ''}
      {@const rawPrefix = Array.from(title).slice(0, 24).join('')}
      {@const wordBreak = rawPrefix.lastIndexOf(' ')}
      {@const titlePrefix = rawPrefix.length < title.length && wordBreak >= 12 ? rawPrefix.slice(0, wordBreak) : rawPrefix}
      {@const continuation = !frame && messages.length === 1 && normalized.startsWith(title) && normalized.length > titlePrefix.length}
      {@const shortTitle = depth !== 'overview' && continuation && titlePrefix.length < title.length ? `${titlePrefix}…` : title}
      {@const preview = continuation ? `…${normalized.slice(titlePrefix.length)}` : recent?.body}
      {@const item = layout[thread.id]}
      {@const sharedQuestion = data.questions.find(q => q.thread === thread.id && q.state !== 'answered' && q.state !== 'superseded' && q.affects.length)}
      <article class="note" class:chosen={selected === thread.id} class:needs-attention={thread.status.needs_me} data-thread={thread.id} data-kind={board.target.kind} style:left={`${item.x}px`} style:top={`${item.y}px`} style:height={`${item.height}px`}>
        <div class="note-top"><span class="status">{thread.status.label}</span>{#if depth !== 'overview'}<button class="grip" aria-label={`Move ${threadTitle(data, thread)}`} onpointerdown={e => begin(e, thread.id, index)} onpointermove={move} onpointerup={() => drag = null} onpointercancel={() => drag = null} onclick={() => { if (moved) { moved = false; return; } positions[thread.id] = { x: item.x === 0 ? 246 : 0, y: item.y }; }}>⠿</button>{/if}</div>
        <button class="note-content" aria-label={`Open conversation: ${threadTitle(data, thread)}`} aria-pressed={selected === thread.id} onclick={() => open(thread.id)}>
          <h3>{shortTitle}</h3>
          <InputStatus {data} {thread} {connected} {pending} {busy} />
          {#if kept(thread.id)}<p class="kept">{kept(thread.id)} {written.toLowerCase()}</p>{/if}
          {#if sharedQuestion}<p class="affected">Shared choice · {sharedQuestion.affects.length} affected · inspect ↗</p>{/if}
          {#if depth !== 'overview'}
            {#if frame || continuation || (recent && normalized !== title)}<p class="summary">{frame ? frame.summary : preview}</p>{/if}
            {#if frame}<p class="next"><span>{thread.interpretation?.current ? 'NEXT' : 'EARLIER INTERPRETATION'}</span> {frame.next}</p>{/if}
          {/if}
          <div class="note-foot"><span>{actorName(data, thread.session)}</span><span>{thread.coverage.count} ↗</span></div>
        </button>
      </article>
    {/each}
    {#if !board.threads.length && !drafting}<button class="empty-board" onclick={startNote}><strong>No conversations yet.</strong><span>Start a conversation on this board.</span><span class="empty-action">Write a message ↗</span></button>{/if}
  </div>
</section>

<style>
  .board { width: 534px; max-width: 100%; flex: 0 0 auto; padding: 6px 0 0; border-top: 2px solid #1c1c1c; background: #fff; }
  .board-heading { display: flex; gap: 12px; justify-content: space-between; align-items: center; }.kind { display: inline-block; font-size: 11px; line-height: 15px; padding: 0 5px; border: 1px solid #bbb; border-radius: 8px; color: #555; text-transform: lowercase; }.board-heading h2 { margin: 2px 0 0; font-size: 18px; line-height: 1.4; overflow-wrap: anywhere; }.add { font-size: 13px; background: none; border: 1px solid #bbb; padding: 2px 8px; white-space: nowrap; color: #1a4fa0; }.new-note { margin: 0 0 10px; border: 1px dashed #bbb; border-radius: 8px; overflow: hidden; }.new-note :global(.composer) { border-top: 0; }.kept { margin: 2px 0; font-size: 12px; font-weight: 600; color: #7a4a00; flex-shrink: 0; }
  .board-line { margin: 2px 0 10px; padding-bottom: 6px; border-bottom: 1px solid #eee; color: #666; font-size: 12px; }.notes { position: relative; }
  .note { position: absolute; width: 238px; padding: 8px 10px; background: #fff; border: 1px solid #c9c9c9; border-radius: 8px; overflow: hidden; }.note.needs-attention { border-left: 5px solid #d1242f; }.chosen { outline: 2px solid #1c1c1c; outline-offset: 2px; }
  .note-top { display: flex; justify-content: space-between; align-items: center; min-height: 22px; }.status { color: #555; font-size: 11px; line-height: 15px; padding: 0 6px; border: 1px solid #bbb; border-radius: 8px; }.needs-attention .status { color: #d1242f; border-color: #d1242f; font-weight: 600; }.grip { border: 0; background: transparent; padding: 2px 4px; color: #666; cursor: grab; touch-action: none; }
  .note-content { display: flex; flex-direction: column; width: 100%; height: calc(100% - 22px); overflow: auto; padding: 0; background: transparent; border: 0; text-align: left; border-radius: 0; color: #1c1c1c; }.note-content:hover { background: #f6f8fc; }
  h3 { flex-shrink: 0; margin: 4px 0; font-size: 15px; font-weight: 700; line-height: 1.4; color: #1c1c1c; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }.summary { margin: 4px 0; font-size: 12px; line-height: 1.45; color: #555; display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }.affected { margin: 3px 0; font-size: 12px; color: #7a4a00; }.next { margin: 5px 0 0; font-size: 12px; color: #666; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }.next span { font-size: 11px; font-weight: 700; }.note-foot { display: flex; width: 100%; justify-content: space-between; gap: 10px; margin-top: auto; padding-top: 6px; font-size: 12px; color: #777; }.note-foot span:first-child { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .empty-board { width: 100%; min-height: 120px; border: 1px dashed #ccc; background: #fff; display: flex; flex-direction: column; align-items: flex-start; justify-content: center; gap: 4px; padding: 12px; color: #666; font-size: 13px; text-align: left; }.empty-board strong { color: #1c1c1c; }.empty-action { margin-top: 4px; color: #1a4fa0; }
  .overview { width: 340px; }.overview .notes { display: grid; gap: 8px; padding-bottom: 4px; }.overview .note { position: static; width: 100%; min-height: 100px; height: auto !important; }.overview .note-content { height: auto; overflow: visible; }.overview h3 { font-size: 13px; }
  @media (max-width: 650px), (pointer: coarse) { .add { min-height: 44px; } }
  @media (max-width: 650px) { .board { width: 100%; }.notes { display: grid; gap: 10px; height: auto !important; padding-bottom: 4px; }.note { position: static; width: 100%; min-height: 130px; height: auto !important; }.grip { display: none; }.overview .note { min-height: 100px; height: auto !important; } }
</style>
