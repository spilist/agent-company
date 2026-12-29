<script lang="ts">
  import type { Snippet } from 'svelte';

  let { label, thread = false, open = false, compact = false, decision = false, submit, top, field, row, after }: {
    label: string;
    thread?: boolean;
    open?: boolean;
    compact?: boolean;
    decision?: boolean;
    submit: () => void;
    top?: Snippet;
    field: Snippet;
    row: Snippet;
    after?: Snippet;
  } = $props();
  function reveal(stack: HTMLElement) {
    const observer = new MutationObserver(changes => { for (const node of changes.flatMap(change => [...change.addedNodes])) if (node instanceof HTMLElement && node.matches('.problem, .recovery, .closed-target')) node.scrollIntoView({ block: 'nearest' }); });
    observer.observe(stack, { childList: true, subtree: true });
    return () => observer.disconnect();
  }
</script>

<form class="composer" class:keyboard-open={open} class:compact class:thread-composer={thread} class:board-keyboard={!thread && open} data-decision-composer={decision ? '' : undefined} aria-label={`${label} composer`} onsubmit={e => { e.preventDefault(); submit(); }}>
  <div class="above"><div class="stack" {@attach reveal}>{@render top?.()}</div></div>
  <div class="dock">
    {@render field()}
    <div class="row">{@render row()}</div>
  </div>
  {@render after?.()}
</form>

<style>
  .composer { position: relative; z-index: 3; padding: var(--g3) var(--g5) var(--space-dock); display: flex; flex-direction: column; flex: 0 1 auto; min-width: 0; min-height: 0; border-top: 1px solid var(--line); background: var(--bg); }
  :global(.frame > .board-stack) > .composer { padding: var(--g3) var(--space-board-right) var(--g3) var(--space-board-left); }
  .above { display: flex; flex-direction: column-reverse; flex: 0 1000 auto; min-height: 0; max-height: calc(var(--app-height, 100dvh) * .4); overflow-y: auto; overscroll-behavior: contain; }
  .above:has(> .stack > :global(*)) { margin-bottom: var(--g2); }
  .above:has(:global(.keyboard-open)) { min-height: var(--tap); flex-shrink: 1; }
  .composer:has(.above :global(.keyboard-open)) > .dock, .composer.keyboard-open:has(.stack > :global(:is(.problem, .recovery, .closed-target))) > .dock { flex-shrink: 1000; }
  .composer:has(.above :global(.keyboard-open)) { min-height: calc(var(--tap) * 3 + var(--g10)); }
  .stack:has(:global(.editing)) > :global(.offers) { order: -1; }
  .stack { display: grid; grid-template-columns: minmax(0, 1fr); gap: var(--g2); flex: none; }
  .composer.keyboard-open:has(.stack > :global(:is(.problem, .recovery, .closed-target))) > .above { flex-shrink: 1; }
  .dock { display: flex; flex-wrap: wrap; align-items: end; justify-content: end; gap: var(--g1); min-height: var(--tap); }
  .composer .dock > :global(.text) { flex: 1 1 12em; width: auto; min-width: 0; max-width: 100%; min-height: var(--tap); max-height: min(168px, calc(var(--app-height, 100dvh) * .22)); field-sizing: content; resize: none; font-size: var(--fs-read); line-height: 1.4; padding: var(--g3) var(--g4); }
  .row { display: flex; align-items: center; justify-content: end; min-width: 0; max-width: 100%; }
  .row > :global(button) { position: relative; flex: none; display: grid; place-items: center; min-width: var(--tap); min-height: var(--tap); padding: 0; background: transparent; color: var(--fg); }
  .row > :global(.labeled) { flex: 0 1 auto; min-width: auto; padding: 0 var(--g2); font-size: var(--fs-ui); line-height: 1.2; }
  .row > :global(.send) { border-radius: 50%; background: var(--fg); color: var(--bg); }
  .row > :global(.send.labeled) { flex: none; border-radius: var(--r-l); padding: 0 var(--g3); font-weight: 700; }
  .row > :global(.send:disabled) { background: var(--surface); color: var(--dim); opacity: 1; }
  .row > :global(.send:disabled svg) { opacity: var(--off); }
  .row :global(sup) { position: absolute; top: 0; right: 0; padding: 0 var(--g2); border-radius: var(--r-l); background: var(--bg); color: var(--fg); box-shadow: inset 0 0 0 1px var(--fg); font-size: var(--fs-meta); line-height: 1.4; }
  .row :global(:is(.voice, .tip)) { display: none; }
  .row :global(.tip) { position: absolute; bottom: calc(100% + 6px); right: 0; width: max-content; max-width: var(--width-tip); padding: var(--g2) var(--g3); background: var(--fg); color: var(--bg); font-size: var(--fs-ui); font-weight: 400; z-index: 10; }
  .composer :global(input[type=file]) { display: none; }
  .composer :global(.thumbs) { display: flex; flex: none; flex-wrap: wrap; gap: var(--g2); align-items: end; max-height: min(90px, calc(var(--app-height, 100dvh) * .16)); overflow-y: auto; padding: var(--space-thumb) var(--space-thumb) 0 0; }
  .dock > :global(.thumbs) { flex: none; width: 100%; }
  .composer :global(.thumbs a:focus-visible) { display: block; outline-offset: -2px; }
  .composer :global(.thumbs img) { display: block; width: var(--width-thumb); height: 56px; object-fit: cover; border: 1px solid var(--line-strong); border-radius: var(--r-s); }
  .composer :global(.thumb) { position: relative; display: block; }
  .composer :global(.unattach) { position: absolute; top: calc(-1 * var(--space-thumb)); right: calc(-1 * var(--space-thumb)); width: var(--tap); height: var(--tap); padding: 0; display: flex; justify-content: center; align-items: center; background: transparent; }
  .composer :global(.unattach span) { width: var(--width-dismiss); height: 22px; line-height: 22px; font-size: 16px; border-radius: 50%; background: var(--bg); }
  .composer :global(.problem) { margin: 0; font-size: var(--fs-body); color: var(--err); overflow-wrap: anywhere; }
  .composer :global(.composer-uploading) { margin: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  .thread-composer :global(.vkb) { padding-bottom: 0; }
  .board-keyboard :global(.vkb) { padding-bottom: var(--space-inset); }
  @media (max-height: 500px) and (pointer: coarse) {
    .board-keyboard :global(.vkb) { --kh: 44px; --kf: 16px; --khint: 9px; }
  }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) {
    .row > :global(button:enabled:not(.send):hover) { background: var(--surface-hi); }
    .row :global(.action:enabled:hover .tip), .row :global(.action:focus-visible .tip) { display: block; }
    .composer:has(:global(textarea:focus)) :global(.action:hover .tip) { display: none; }
  }
  @media (max-width: 650px) { .composer .dock > :global(.text) { flex-basis: auto; } }
  @media (pointer: coarse) { .row > :global(.voice) { display: grid; } }
  .composer.compact > .dock { --words: minmax(var(--tap), auto); --actions: ; --pictures: ; display: grid; grid-template: var(--pictures) var(--words) var(--actions) / minmax(0, 1fr) auto; }
  .composer.compact > .dock > :global(.text) { align-self: stretch; }
  .composer.compact > .dock > :global(.thumbs) { grid-column: 1 / -1; flex-wrap: nowrap; overflow: auto hidden; }
  .composer.compact > .dock > .row > :global(.labeled) { padding: 0 var(--g1); }
  .composer.compact > .dock > .row > :global(.send.labeled) { padding: 0 var(--g2); }
  @media (max-width: 650px), (min-width: 900px) {
    .composer.compact > .dock { --actions: var(--tap); min-height: calc(var(--tap) * 2 + var(--g1)); }
    .composer.compact > .dock > :global(.text), .composer.compact > .dock > .row { grid-column: 1 / -1; }
    .composer.compact > .dock > .row { justify-self: end; }
  }
  .composer[data-decision-composer]:not(.compact) > .dock > :global(.text) { flex: 1 0 100%; }
  @media (max-width: 650px) {
    .composer:not(.compact) > .dock > :global(.text) { flex: 1 0 100%; }
    .composer:not(.compact) > .dock > .row { flex: 1 0 100%; }
  }
  @media (min-height: 741px) {
    .composer.compact > .dock:has(> :global(.thumbs)) { --pictures: auto; min-height: calc(var(--tap) * 2 + 56px + var(--space-thumb) + var(--g1) * 2); }
  }
  @media (max-height: 500px) { .composer.compact > .dock > .row > :global(.voice) { display: none; } }
  @media (max-height: 740px) {
    .composer.compact > .dock:has(> :global(.thumbs)) { grid-template-columns: calc(var(--width-thumb) + var(--space-thumb)) minmax(0, 1fr) auto; }
    .composer.compact > .dock > :global(.thumbs) { grid-column: 1; flex-wrap: wrap; overflow: hidden auto; }
    .composer.compact > .dock > :global(.thumbs + .text) { grid-column: 2; }
  }
  @media (max-width: 340px) { .composer.compact > .dock > .row > :global(.voice) { display: none; } }
  @media (max-width: 650px), (pointer: coarse) { :global(.board-stack) > .composer.board-keyboard { padding: var(--g3) var(--g5); position: fixed; z-index: 25; left: 0; right: 0; bottom: 0; max-height: 100%; overflow-y: auto; } }
</style>
