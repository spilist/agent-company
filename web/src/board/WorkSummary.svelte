<script lang="ts">
  import Notice from '../shared/Notice.svelte';
  import { addressOf, placeOf, threadTitle } from '../threads/threads.ts';
  import { inside } from '../shared/basics.ts';
  import type { BoardListing } from './board.ts';
  let { data, root, open, zoom, settings, repo = '' }: { repo?: string; settings: () => void; data: BoardListing; root: string; open: (thread: string) => void; zoom: (key: string) => void } = $props();
  const home = $derived(data.home), stalled = $derived(home?.stalled), receiver = $derived(stalled?.main_receiver);
  const requests = $derived((home?.requests ?? []).flatMap(id => data.threads.filter(t => t.id === id)));
  const asked = $derived(repo ? 0 : (home?.requests?.length ?? 0) + (home?.requests_more ?? 0));
  const checks = $derived(repo ? '' : [stalled?.conditions_attention ? `${stalled.conditions_attention} need attention` : '', stalled?.conditions_unknown ? `${stalled.conditions_unknown} unknown` : ''].filter(Boolean).join(', '));
</script>

{#if stalled && (stalled.main_missing || receiver || stalled.wip_full || checks || asked || (home?.external_pulls && (home.external_pulls.pulls.length || home.external_pulls.state === 'unknown')))}
  <section class="board-section" aria-label="What is stopped" data-work-summary>
    {#if home?.external_pulls && (home.external_pulls.pulls.length || home.external_pulls.state === 'unknown')}
      <section class="board-row" aria-label="External contributions">
        <b>External contributions{home.external_pulls.state === 'unknown' ? ' · status unknown' : ''}</b>
        {#each home.external_pulls.pulls as pull (pull.number)}
          <p><a href={`https://github.com/spilist/agent-company/pull/${pull.number}`} target="_blank" rel="noopener noreferrer">#{pull.number} {pull.title}</a> · {pull.author}</p>
        {/each}
      </section>
    {/if}
    {#if stalled.main_missing}<Notice id="workspace-main-wait" class="board-alert" data-stall="main"><b>No company lead is connected</b> Your message stays on the board until an owner connects.</Notice>{/if}
    {#if receiver}<Notice id="workspace-main-receiver" class="board-alert" data-stall="main-receiver"><b>Main cannot receive messages: {receiver.label}</b> {receiver.detail ? `${receiver.detail}. ` : ''}{receiver.pending} {receiver.pending === 1 ? 'message waits' : 'messages wait'}. {receiver.action}.</Notice>{/if}
    {#if stalled.wip_full}<Notice id="workspace-wip-limit" class="board-row" data-stall="wip"><b>Goal limit reached · {stalled.wip_open} open, limit {stalled.wip_limit}</b><span>Close a goal or raise the limit in Settings.</span></Notice>{/if}
    {#if checks}
      <details class="board-row" data-stall="conditions"><summary><Notice id="workspace-condition-checks" tag="b">Standing checks · {checks}</Notice>{#if stalled.attention?.[0]}<span class="brief">{stalled.attention[0]}</span>{/if}</summary>
        {#each stalled.attention ?? [] as line}<p>{line}</p>{/each}
        {#if stalled.conditions_board}{@const board = stalled.conditions_board}<p><a href={addressOf(data, root, board)} onclick={e => inside(e, () => zoom(board))}>More checks</a></p>{/if}
      </details>
    {/if}
    {#if asked}
      <details class="board-row" data-requests>
        <summary><b>{asked} of your requests {asked === 1 ? 'has' : 'have'} no new task or recorded answer from main yet</b>{#if requests[0]}<span class="brief">{threadTitle(data, requests[0])}{asked > 1 ? `, and ${asked - 1} more` : ''}</span>{/if}</summary>
        {#each requests as thread (thread.id)}<p><a href={addressOf(data, root, placeOf(data, thread), thread.id)} onclick={e => inside(e, () => open(thread.id))}>{threadTitle(data, thread)}</a></p>{/each}
        {#if home?.requests_more}<p>{home.requests_more} more under Recent</p>{/if}
      </details>
    {/if}
  </section>
{/if}

<style>
  .brief { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 1; line-clamp: 1; overflow: hidden; }
  @container stage (max-width: 700px) { .brief { -webkit-line-clamp: 2; line-clamp: 2; } }
</style>
