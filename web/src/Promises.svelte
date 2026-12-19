<script lang="ts">
  import { actorName, type Workspace } from './workspace.ts';
  let { data, open, send }: { data: Workspace; open: (thread: string) => void; send?: (command: Record<string, unknown>) => Promise<boolean> } = $props();
  const outstanding = $derived((data.promises ?? []).filter(p => p.status === 'open').sort ( (a, b) => a.deadline.localeCompare(b.deadline)));
  const closed = $derived((data.promises ?? []).filter(p => p.status !== 'open').toReversed());
  const findings = $derived((data.promise_findings ?? []).filter(f => f.status === 'open'));
</script>
{#if outstanding.length || closed.length || findings.length}<section class="promises board-card" aria-label="Promises">
  {#if outstanding.length}
  <h2>Open promises · {outstanding.length}</h2>
    <ul>{#each outstanding as promise (promise.id)}<li><button onclick={() => open(promise.thread)}><strong>{actorName(data, promise.actor)}</strong> · {promise.checkable ? (promise.overdue ? 'Overdue' : 'Due') : '확인 불가'} <time datetime={promise.deadline}>{new Date(promise.deadline).toLocaleString()}</time><br />{promise.body}{#if promise.outcome_reference}<br />→ {promise.outcome_kind} {promise.outcome_reference}{promise.outcome_phase ? ` (${promise.outcome_phase})` : ''}{promise.outcome_holds ? ' · 조건 충족' : ''}{/if}</button></li>{/each}</ul>
  {/if}
  {#if findings.length}
  <h2>Unrecorded promise findings · {findings.length}</h2>
    <ul>{#each findings as finding (finding.id)}<li>{#if finding.thread}<button onclick={() => open(finding.thread!)}><strong>{finding.probability.toFixed(2)}</strong> · {finding.utterance_text}<br /><span class="muted">source: {finding.source_text}</span>{#if finding.command}<br /><code>{finding.command}</code>{/if}</button>{:else}<strong>{finding.probability.toFixed(2)}</strong> · {finding.utterance_text}<br /><span class="muted">source: {finding.source_text}</span>{/if}{#if send && (finding.thread || data.threads[0]?.id)}<button type="button" onclick={() => { const thread = finding.thread ?? data.threads[0]?.id; if (thread) void send!({ operation: 'dismiss_promise_finding', thread, finding: finding.id, reason: 'Marked not a promise from the board' }); }}>Not a promise</button>{/if}</li>{/each}</ul>
  {/if}
  {#if closed.length}
  <h2>Closed promises · {closed.length}</h2>
    <ul>{#each closed as promise (promise.id)}<li><button onclick={() => open(promise.thread)}><strong>{actorName(data, promise.actor)}</strong> · {promise.status === 'fulfilled' ? 'Fulfilled' : 'Withdrawn'} <time datetime={promise.deadline}>{new Date(promise.deadline).toLocaleString()}</time><br />{promise.body}{#if promise.evidence}<br />Evidence: {promise.evidence}{/if}{#if promise.reason}<br />Reason: {promise.reason}{/if}</button></li>{/each}</ul>
  {/if}
</section>{/if}
<style>
  .promises { margin: var(--g5) 0; }
  h2 { font-size: var(--fs-read); margin: 0 0 var(--g2); } ul { list-style: none; margin: 0; padding: 0; } li + li { border-top: 1px solid var(--line); } button { text-align: left; background: none; color: inherit; padding: var(--g2) 0; width: 100%; overflow-wrap: anywhere; font-size: var(--fs-ui); } @media (hover: hover) and (pointer: fine) and (not (any-pointer: coarse)) { button:hover { text-decoration: underline; } }
</style>
