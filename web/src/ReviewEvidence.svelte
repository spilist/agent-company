<script lang="ts">
  import { latestReport, type Proposal, type Workspace } from './workspace.ts';
  let { proposal, data }: { proposal: Proposal | undefined; data: Workspace } = $props();
  const target = $derived(data.threads.find(t => t.id === proposal?.thread)?.target);
  const head = $derived(target?.kind === 'task' ? latestReport(data, target.id)?.commit : null);
</script>
{#if proposal}
  <p class="muted">{proposal.critique_status} · {proposal.critique?.reason ?? 'Legacy coverage unknown'}</p>
  {#each proposal.reviews ?? [] as critique}
    <details><summary>{critique.lens} · delivered {critique.verdict} · {critique.complete ? 'complete' : 'incomplete'} · {critique.available ? 'available' : 'unavailable'}{critique.commit ? ` · for ${critique.commit.slice(0, 7)}${!head ? ' · reported head unknown' : critique.commit === head ? '' : ' · not the reported head'}` : ''}</summary>
      <p>Context: <code>{critique.context}</code> · recorded by {critique.recorder}{#if critique.receipt}{' · receipt '}<code>{critique.receipt}</code>{/if}</p><p>{critique.provenance}</p><p>Unread scope: {critique.unread}</p>
      {#each critique.evidence as evidence}<p>{evidence.observation} · <code>{evidence.reference}</code></p>{/each}
      {#each critique.findings as finding}<p><strong>{finding.id}:</strong> {finding.description}</p>{#each finding.evidence as evidence}<p>{evidence.observation} · <code>{evidence.reference}</code></p>{/each}{/each}
      {#each critique.dispositions as disposition}<p><strong>{disposition.finding}</strong> · {disposition.decision}: {disposition.reason}</p>{#each disposition.resolution as evidence}<p>{evidence.observation} · <code>{evidence.reference}</code></p>{/each}{/each}
      {#if critique.disposition_history.length}<details><summary>Disposition history</summary>{#each critique.disposition_history as record}<p>{record.actor} · {record.recorded_at}</p>{#each record.dispositions as disposition}<p><strong>{disposition.finding}</strong> · {disposition.decision}: {disposition.reason}</p>{/each}{/each}</details>{/if}
    </details>
  {/each}
{/if}
<style>details { margin: var(--g7) 0; font-size: var(--fs-ui); } summary { cursor: pointer; font-weight: 600; } code { overflow-wrap: anywhere; }</style>
