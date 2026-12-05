<script lang="ts">
  import type { Proposal } from './workspace.ts';
  let { proposal }: { proposal: Proposal | undefined } = $props();
</script>
{#if proposal}
  <p class="muted">{proposal.critique?.required === 0 ? 'Independent critique not selected' : proposal.review_ready ? 'Required critique recorded' : 'Required critique incomplete'} · {proposal.critique?.reason ?? 'Legacy coverage unknown'}</p>
  {#each proposal.reviews as critique}
    <details><summary>{critique.lens} · delivered {critique.verdict} · {critique.complete ? 'complete' : 'incomplete'} · {critique.available ? 'available' : 'unavailable'}</summary>
      <p>Context: <code>{critique.context}</code> · recorded by {critique.recorder}</p><p>{critique.provenance}</p><p>Unread scope: {critique.unread}</p>
      {#each critique.evidence as evidence}<p>{evidence.observation} · <code>{evidence.reference}</code></p>{/each}
      {#each critique.findings as finding}<p><strong>{finding.id}:</strong> {finding.description}</p>{#each finding.evidence as evidence}<p>{evidence.observation} · <code>{evidence.reference}</code></p>{/each}{/each}
      {#each critique.dispositions as disposition}<p><strong>{disposition.finding}</strong> · {disposition.decision}: {disposition.reason}</p>{#each disposition.resolution as evidence}<p>{evidence.observation} · <code>{evidence.reference}</code></p>{/each}{/each}
      {#if critique.disposition_history.length}<details><summary>Disposition history</summary>{#each critique.disposition_history as record}<p>{record.actor} · {record.recorded_at}</p>{#each record.dispositions as disposition}<p><strong>{disposition.finding}</strong> · {disposition.decision}: {disposition.reason}</p>{/each}{/each}</details>{/if}
    </details>
  {/each}
{/if}
<style>details { margin: 16px 0; font-size: .8rem; } summary { cursor: pointer; font-weight: 600; } code { overflow-wrap: anywhere; }</style>
