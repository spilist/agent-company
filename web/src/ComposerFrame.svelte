<script lang="ts">
  import type { Snippet } from 'svelte';

  let { label, thread = false, open = false, decision = false, submit, top, field, between, row, tail, after }: {
    label: string;
    thread?: boolean;
    open?: boolean;
    decision?: boolean;
    submit: () => void;
    top?: Snippet;
    field: Snippet;
    between?: Snippet;
    row: Snippet;
    tail?: Snippet;
    after?: Snippet;
  } = $props();
  function reveal(stack: HTMLElement) {
    const observer = new MutationObserver(changes => { for (const node of changes.flatMap(change => [...change.addedNodes])) if (node instanceof HTMLElement && node.matches('.problem, .recovery, .closed-target')) node.scrollIntoView({ block: 'nearest' }); });
    observer.observe(stack, { childList: true, subtree: true });
    return () => observer.disconnect();
  }
  function reserve(form: HTMLFormElement) {
    const stage = form.parentElement;
    if (!stage?.matches('.stage')) return;
    const observer = new ResizeObserver(() => stage.style.setProperty('--request-height', getComputedStyle(form).position === 'sticky' ? `${form.offsetHeight}px` : '0px'));
    observer.observe(form);
    return () => { observer.disconnect(); stage.style.removeProperty('--request-height'); };
  }
</script>

<form {@attach reserve} class="composer" class:keyboard-open={open} class:thread-composer={thread} class:board-keyboard={!thread && open} data-decision-composer={decision ? '' : undefined} aria-label={`${label} composer`} onsubmit={e => { e.preventDefault(); submit(); }}>
  <div class="above"><div class="stack" {@attach reveal}>{@render top?.()}</div></div>
  <div class="dock">
    <div class="words">{@render field()}{@render between?.()}</div>
    <div class="row">{@render row()}</div>
    {@render tail?.()}
  </div>
  {@render after?.()}
</form>

<style>
  .composer { position: relative; z-index: 3; padding: var(--g3) var(--g5); display: flex; flex-direction: column; min-width: 0; border-top: 1px solid var(--line); }
  .above { display: flex; flex-direction: column-reverse; flex: 0 1000 auto; min-height: 0; max-height: calc(var(--app-height, 100dvh) * .4); overflow-y: auto; overscroll-behavior: contain; }
  .above:has(> .stack > :global(*)) { margin-bottom: var(--g2); }
  .above:has(:global(.keyboard-open)) { min-height: var(--tap); flex-shrink: 1; }
  .composer:has(.above :global(.keyboard-open)) > .dock { flex-shrink: 1000; }
  .stack:has(:global(.editing)) > :global(.offers) { order: -1; }
  .stack { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--g2); flex: none; }
  .dock, .words { display: flex; flex-direction: column; gap: var(--g2); min-height: 0; }
  .dock { min-height: calc(var(--tap) * 2 + var(--g2)); }
  .composer.keyboard-open:has(.stack > :global(:is(.problem, .recovery, .closed-target))) > .above { flex-shrink: 1; }
  .composer.keyboard-open:has(.stack > :global(:is(.problem, .recovery, .closed-target))) > .dock { flex-shrink: 1000; }
  .words { min-height: var(--tap); overflow: clip; overflow-clip-margin: var(--g2); }
  .composer .words > :global(.thumbs) { flex: none; }
  .composer :global(.text) { flex: 0 100 auto; }
  :global(.board-stack:where(.stage)) > .composer { order: 2; flex: none; position: sticky; bottom: 0; background: var(--bg); }
  :global(:is(.board-stack, .pane)) > .composer .row { gap: var(--g0); align-items: end; }
  :global(:is(.board-stack, .pane)) > .composer .row > :global(button) { padding: 0; min-height: var(--tap); }
  :global(:is(.board-stack, .pane)) > .composer .row > :global(button:not(.send)) { background: transparent; }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { :global(:is(.board-stack, .pane)) > .composer .row > :global(button:not(.send):hover) { background: var(--surface-hi); } }
  :global(:is(.board-stack, .pane)) > .composer :global(.send) { box-shadow: none; border-radius: 50%; background: var(--fg); color: var(--bg); }
  :global(:is(.board-stack, .pane)) > .composer :global(.send.labeled) { border-radius: var(--r-l); padding: 0 var(--g3); font-size: var(--fs-ui); font-weight: 700; white-space: nowrap; }
  :global(:is(.board-stack, .pane)) > .composer .row > :global(button.labeled:not(.send)) { padding: 0 var(--g2); font-size: var(--fs-ui); white-space: nowrap; }
  :global(:is(.board-stack, .pane)) > .composer :global(.send:disabled) { background: var(--surface); color: var(--dim); opacity: 1; }
  :global(:is(.board-stack, .pane)) > .composer :global(.send:disabled svg) { opacity: var(--off); }
  .row :global(svg) { vertical-align: middle; }
  .row { display: flex; gap: var(--g2); align-items: stretch; justify-content: flex-end; }
  .composer :global(.attach) { margin-right: auto; }
  .composer :global(.text) { min-width: 0; min-height: 42px; max-height: min(168px, calc(var(--app-height, 100dvh) * .22)); field-sizing: content; resize: none; font-size: var(--fs-read); line-height: 1.4; padding: var(--g4); }
  .composer :global(:is(.send, .attach, .write)) { min-height: 42px; min-width: var(--tap); line-height: 1.15; }
  .composer :global(.attach) { padding: 0 var(--g2); font-size: var(--fs-title); color: var(--fg-muted); }
  .composer :global(:is(.write, .send)) { padding: var(--g0) var(--g5); font-size: var(--fs-body); }
  .composer :global(.send) { font-weight: 700; box-shadow: inset 0 0 0 2px var(--fg); }
  .composer :global(.action) { position: relative; font-size: 20px; }
  .composer :global(.tip) { display: none; position: absolute; bottom: calc(100% + 6px); right: 0; width: max-content; max-width: var(--width-tip); padding: var(--g2) var(--g3); background: var(--fg); color: var(--bg); font-size: var(--fs-ui); z-index: 10; }
  .composer :global(input[type=file]) { display: none; }
  .composer :global(.thumbs) { display: flex; flex-wrap: wrap; gap: var(--g2); align-items: end; max-height: min(90px, calc(var(--app-height, 100dvh) * .16)); overflow-y: auto; padding: var(--space-thumb) var(--space-thumb) 0 0; min-height: 0; }
  .composer :global(.thumbs a:focus-visible) { display: block; outline-offset: -2px; }
  .composer :global(.thumbs img) { display: block; width: var(--width-thumb); height: 56px; object-fit: cover; border: 1px solid var(--line-strong); border-radius: var(--r-s); }
  .composer :global(.thumb) { position: relative; display: block; }
  .composer :global(.unattach) { position: absolute; top: calc(-1 * var(--space-thumb)); right: calc(-1 * var(--space-thumb)); width: var(--tap); height: 44px; padding: 0; display: flex; justify-content: center; align-items: center; background: transparent; }
  .composer :global(.unattach span) { width: var(--width-dismiss); height: 22px; line-height: 22px; font-size: 16px; border-radius: 50%; background: var(--bg); }
  .composer :global(.problem) { margin: 0; font-size: var(--fs-body); color: var(--err); overflow-wrap: anywhere; }
  .composer :global(.composer-uploading) { margin: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  .thread-composer :global(.vkb) { padding-bottom: 0; }
  .board-keyboard :global(.vkb) { padding-bottom: var(--space-inset); }
  @media (max-height: 740px) and (max-width: 899px) {
    .composer.keyboard-open .words { flex-direction: row; }
    .composer.keyboard-open .words > :global(.text) { flex: 1; }
    .composer.keyboard-open .words > :global(.thumbs) { flex: 0 0 calc(var(--width-thumb) + var(--space-thumb)); }
  }
  @media (max-height: 500px) and (min-width: 651px) and (max-width: 899px) {
    .composer.keyboard-open .dock { flex-direction: row; align-items: end; min-height: var(--tap); }
    .composer.keyboard-open .words { flex: 1 0 62%; min-width: 0; }
    .composer.keyboard-open .row { min-width: 0; }
    :global(:is(.board-stack, .pane)) > .composer.keyboard-open .row > :global(button.labeled:not(.send)) { white-space: normal; }
  }
  @media (max-height: 500px) and (pointer: coarse) {
    .board-keyboard :global(.vkb) { --kh: 44px; --kf: 16px; --khint: 9px; }
  }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) {
    .composer :global(.action:enabled:hover .tip), .composer :global(.action:focus-visible .tip) { display: block; }
    .composer:has(:global(textarea:focus)) :global(.action:hover .tip) { display: none; }
  }
  @media (max-width: 650px), (pointer: coarse) { .composer :global(.text) { font-size: var(--fs-input); } }
  @media (max-width: 650px), (pointer: coarse) { :global(body.kb .board-stack) > .composer:not(.thread-composer):focus-within:has(:global(.text)) { border-width: 1px 0 0; border-color: var(--line); border-radius: 0; outline: 0; } }
  @media (max-width: 650px), (pointer: coarse) { .composer.board-keyboard, :global(body.kb) .composer:not(.thread-composer):focus-within { padding: var(--g3) var(--g5); border-top: 1px solid var(--line); background: var(--bg); position: fixed; z-index: 25; left: 0; right: 0; bottom: 0; max-height: 100%; overflow-y: auto; } .composer :global(:is(.send, .attach, .write)), .row > :global(button) { min-height: var(--tap); min-width: var(--tap); }.composer :global(.text) { min-height: var(--tap); }.composer :global(.unattach) { min-height: var(--tap); min-width: var(--tap); } }
</style>
