<script lang="ts">
  import { attemptLabel, waiting } from './input-status.ts';
  import { actorName, type Thread } from '../threads/threads.ts';
  import type { DeliveryState } from './input-status.ts';
  let { data, thread }: { data: DeliveryState; thread: Thread } = $props();
  const attempts = $derived(data.delivery.attempts.filter(a => a.thread === thread.id).slice().reverse());
  const recipients = $derived(data.delivery.pending.filter(p => p.thread === thread.id));
  const any = $derived(attempts.length || recipients.length);
</script>

<details class="work-line" class:empty={!any}><summary>Delivery</summary>{#if any}<section class="delivery" aria-label="Input delivery">
  <h3>Input delivery</h3>
  {#each recipients as pending (pending.session)}
    {@const receiver = data.delivery.receivers.find(r => r.session === pending.session && (!r.refused?.length || r.refused.some(m => data.comments.some(c => c.thread === thread.id && c.id === m.id && (c.amended?.digest ?? c.source.snapshot) === m.digest))))}
    <p>{pending.count} {pending.count === 1 ? 'message waits' : 'messages wait'} for {actorName(data, pending.session)}.{#if pending.due_at} Automated input is held here until <time datetime={pending.due_at}>{new Date(pending.due_at).toLocaleString()}</time>.{/if}</p>
    {#if receiver}<p>{waiting(receiver)}{#if receiver.action} · {receiver.action}{/if} <span class="muted">since <time datetime={receiver.observed_at}>{new Date(receiver.observed_at).toLocaleString()}</time></span></p>{/if}
  {:else}<p class="muted">{thread.session ? 'No input is waiting for this receiver.' : 'Assign a receiver to enable input delivery.'}</p>{/each}
  {#each attempts as attempt (attempt.id)}
    <p class="attempt"><strong>{attempt.seen_at ? 'Input observed' : attemptLabel(attempt)}</strong> <code>{attempt.id}</code> <span class="muted">{attempt.messages.length} {attempt.messages.length === 1 ? 'message' : 'messages'} · {actorName(data, attempt.session)} · <time datetime={attempt.sent_at}>{new Date(attempt.sent_at).toLocaleString()}</time></span></p>
  {/each}
</section>{/if}</details>

<style>
  .work-line.empty { visibility: hidden; }
  .work-line { margin: 0 0 var(--g4); font-size: var(--fs-ui); }.work-line summary { cursor: pointer; line-height: 1.5; font-weight: 700; }
  .delivery { border-top: 1px solid var(--line-strong); margin-top: var(--g9); padding-top: var(--g7); overflow-wrap: anywhere; }
  .attempt { border-top: 1px solid var(--line); padding-top: var(--g3); }
  p { margin: var(--g3) 0; }
</style>
