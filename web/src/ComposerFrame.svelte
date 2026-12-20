<script lang="ts">
  import type { Snippet } from 'svelte';

  let { label, thread = false, open = false, active = true, decision = false, submit, top, field, between, row, after }: {
    label: string;
    thread?: boolean;
    open?: boolean;
    active?: boolean;
    decision?: boolean;
    submit: () => void;
    top?: Snippet;
    field: Snippet;
    between?: Snippet;
    row: Snippet;
    after?: Snippet;
  } = $props();
</script>

<form class="composer" class:keyboard-open={open} class:inactive={!active} class:thread-composer={thread} class:board-keyboard={!thread && open} data-decision-composer={decision ? '' : undefined} aria-label={`${label} composer`} onsubmit={e => { e.preventDefault(); submit(); }}>
  {@render top?.()}
  {@render field()}
  {@render between?.()}
  <div class="row">{@render row()}</div>
  {@render after?.()}
</form>

<style>
  .composer { position: relative; z-index: 3; padding: var(--g3) var(--g5); display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; gap: var(--g2); border-top: 1px solid var(--line); }
  .composer.inactive { display: none; }
  :global(.board-stack) > .composer { padding: 0; border: 0; }
  :global(.board-stack) > .composer:not(.board-keyboard) {
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: end;
    border: 1px solid var(--line-strong);
    border-radius: var(--r-l);
    padding: var(--g1);
    gap: var(--g1);
  }
  :global(.board-stack) > .composer:not(.board-keyboard):focus-within { border-color: var(--fg); }
  :global(.board-stack) > .composer:not(.board-keyboard) > :global(:not(.text, .row, .main-field)) { grid-column: 1 / -1; }
  :global(.board-stack) > .composer:not(.board-keyboard) :global(.text) { padding-inline: var(--g2) 0; border: 0; background: transparent; }
  :global(:is(.board-stack, .pane)) > .composer .row { gap: var(--g0); align-items: end; }
  :global(.board-stack) > .composer:not(.board-keyboard) :global(.tip) { bottom: auto; top: calc(100% + 6px); }
  :global(:is(.board-stack, .pane)) > .composer .row > :global(button) { padding: 0; min-height: var(--tap); }
  :global(:is(.board-stack, .pane)) > .composer .row > :global(button:not(.send)) { background: transparent; }
  :global(.board-stack) > .composer :global(.attach) { margin-right: 0; }
  @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { :global(:is(.board-stack, .pane)) > .composer .row > :global(button:not(.send):hover) { background: var(--surface-hi); } }
  :global(:is(.board-stack, .pane)) > .composer :global(.send) { box-shadow: none; border-radius: 50%; background: var(--fg); color: var(--bg); }
  :global(:is(.board-stack, .pane)) > .composer :global(.send.labeled) { border-radius: var(--r-l); padding: 0 var(--g3); font-size: var(--fs-ui); font-weight: 700; white-space: nowrap; }
  :global(:is(.board-stack, .pane)) > .composer .row > :global(button.labeled:not(.send)) { padding: 0 var(--g2); font-size: var(--fs-ui); white-space: nowrap; }
  :global(:is(.board-stack, .pane)) > .composer :global(.send:disabled) { background: var(--surface); color: var(--dim); opacity: 1; }
  :global(:is(.board-stack, .pane)) > .composer :global(.send:disabled svg) { opacity: var(--off); }
  :global(.board-stack) > .composer:not(.board-keyboard):has(:global(.text:focus-visible)) { outline: 2px solid var(--fg); }
  :global(.board-stack) > .composer:not(.board-keyboard) :global(.text:focus-visible) { outline: 0; }
  .composer > :global(.main-field > .field-head) { position: absolute; width: var(--width-visually-hidden); height: var(--space-hairline); padding: 0; margin: calc(-1 * var(--space-hairline)); overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }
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
  .composer :global(.thumbs) { display: flex; flex-wrap: wrap; gap: var(--g2); align-items: end; max-height: 90px; overflow-y: auto; padding: var(--space-thumb) var(--space-thumb) 0 0; }
  .composer :global(.thumbs a:focus-visible) { display: block; outline-offset: -2px; }
  .composer :global(.thumbs img) { display: block; width: var(--width-thumb); height: 56px; object-fit: cover; border: 1px solid var(--line-strong); border-radius: var(--r-s); }
  .composer :global(.thumb) { position: relative; display: block; }
  .composer :global(.unattach) { position: absolute; top: calc(-1 * var(--space-thumb)); right: calc(-1 * var(--space-thumb)); width: var(--tap); height: 44px; padding: 0; display: flex; justify-content: center; align-items: center; background: transparent; }
  .composer :global(.unattach span) { width: var(--width-dismiss); height: 22px; line-height: 22px; font-size: 16px; border-radius: 50%; background: var(--bg); }
  .composer :global(.problem) { margin: 0; font-size: var(--fs-body); color: var(--err); }
  .composer :global(.composer-uploading) { margin: 0; font-size: var(--fs-ui); color: var(--fg-muted); }
  .thread-composer :global(.vkb) { padding-bottom: 0; }
  .board-keyboard :global(.vkb) { padding-bottom: var(--space-inset); }
  @media (max-height: 740px) and (max-width: 899px) {
    .composer.keyboard-open:has(> :global(.thumbs)) { grid-template-columns: minmax(0, 1fr) calc(var(--width-thumb) + var(--space-thumb)); }
    .composer.keyboard-open > :global(:not(.text, .thumbs, .main-field)) { grid-column: 1 / -1; }
  }
  @media (max-height: 500px) and (min-width: 651px) and (max-width: 899px) {
    .composer.keyboard-open { grid-template-columns: minmax(0, 1fr) auto; }
    .composer.keyboard-open:has(> :global(.thumbs)) { grid-template-columns: minmax(0, 1fr) calc(var(--width-thumb) + var(--space-thumb)) auto; }
    .composer.keyboard-open > .row { grid-column: -2; }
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
