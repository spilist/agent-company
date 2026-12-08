<script lang="ts">
  import type { Workspace, Thread, DeliveryAttempt } from './workspace.ts';
  let { data, thread }: { data: Workspace; thread: Thread } = $props();
  const attempts = $derived(data.delivery.attempts.filter(a => a.thread === thread.id).slice().reverse());
  const pending = $derived(data.delivery.pending.find(p => p.thread === thread.id));
  const connector = $derived(data.delivery.connectors.find(c => c.session === thread.session));
  const labels = { uncertain: 'Delivery uncertain', submitted: 'Notification accepted', received: 'Received by session', stale: 'Stale route', retryable: 'Retry authorized' };
  const observed = { idle: 'Session idle', busy: 'Session working', question: 'Waiting for an answer or approval', unavailable: 'Provider unavailable' };
  function label(attempt: DeliveryAttempt): string {
    if (!attempt.current && ['uncertain', 'submitted'].includes(attempt.phase)) return labels.stale;
    return labels[attempt.phase];
  }
</script>

<section class="delivery" aria-label="Input delivery">
  <h3>Input delivery</h3>
  {#if pending}<p>{pending.count} {pending.count === 1 ? 'message awaits' : 'messages await'} receipt from {data.sessions.find(s => s.id === pending.session)?.label ?? pending.session}.{#if pending.due_at && !pending.blocked_by} Automated input is held here until <time datetime={pending.due_at}>{new Date(pending.due_at).toLocaleString()}</time>.{/if}</p>{:else}<p class="muted">No unread input is awaiting this receiver.</p>{/if}
  {#if connector}
    <p class="muted">Last observed: {observed[connector.availability]} · <time datetime={connector.observed_at}>{new Date(connector.observed_at).toLocaleString()}</time></p>
    {#if connector.availability === 'question' || connector.availability === 'unavailable'}<p>{connector.detail}</p>{/if}
  {:else if thread.session}<p class="muted">No delivery connector has been observed for this session.</p>{:else}<p class="muted">Assign a receiver to enable input delivery.</p>{/if}
  {#each attempts as attempt (attempt.id)}
    <div class="attempt">
      <p class="status"><strong>{label(attempt)}</strong><span class="muted">{attempt.messages.length} {attempt.messages.length === 1 ? 'message' : 'messages'} · {data.sessions.find(s => s.id === attempt.session)?.label ?? attempt.session}</span></p>
      {#if attempt.current && attempt.phase === 'uncertain' && !attempt.messages_received}
        <p>Automatic resend is paused. A manager must establish that the old sender and any in-flight request can no longer submit, and that no submission occurred.</p>
      {:else if attempt.phase === 'submitted' && !attempt.messages_received && attempt.current}<p class="muted">The provider accepted the notification. The session has not confirmed reading its messages.</p>
      {:else if attempt.phase === 'received'}<p class="muted">The session acknowledged this batch after reading. Work completion and knowledge adoption are separate.</p>
      {:else if attempt.messages_received}<p class="muted">The messages have been acknowledged separately; this is not a native delivery receipt.</p>{/if}
      {#if attempt.problem}<p class="problem">{attempt.problem}</p>{/if}
      <details><summary>Delivery evidence</summary>
        <dl><dt>Attempt</dt><dd><code>{attempt.id}</code></dd><dt>Route generation</dt><dd>{attempt.generation}</dd><dt>Provider session</dt><dd><code>{attempt.provider_session}</code></dd><dt>Batch digest</dt><dd><code>{attempt.digest}</code></dd></dl>
        {#if attempt.native_id}<p>Provider submission: <code>{attempt.native_id}</code></p>{/if}
        {#if attempt.received_at}<p>Receipt recorded: {new Date(attempt.received_at).toLocaleString()}</p>{/if}
        {#if attempt.recovery}<p>Retry authorized by {attempt.recovery.actor} at {new Date(attempt.recovery.recorded_at).toLocaleString()}.</p><p>Non-submission: {attempt.recovery.non_submission.observation} <code>{attempt.recovery.non_submission.reference}</code></p><p>Old sender retired: {attempt.recovery.quiescence.observation} <code>{attempt.recovery.quiescence.reference}</code></p>{/if}
      </details>
    </div>
  {/each}
</section>

<style>
  .delivery { border-top: 1px solid #ddd; margin-top: 24px; padding-top: 16px; overflow-wrap: anywhere; }
  .attempt { margin-top: 16px; padding: 8px 0; border-top: 1px solid #eee; }
  .status { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; }
  p { margin: 8px 0; }
  .problem { color: #b3261e; }
  summary { cursor: pointer; }
  dl { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 8px 16px; }
  dd { margin: 0; }
  dt { color: #666; }
</style>
