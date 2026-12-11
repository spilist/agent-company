<script lang="ts">
  import type { Workspace } from './workspace.ts';
  let { data, companyInfo }: { data: Workspace; companyInfo: () => void } = $props();
  const off = $derived(data.actor === 'commander' && data.push != null && data.push.eligible_decisions === 0);
  const failed = $derived(data.actor === 'commander' && data.push != null && data.push.eligible_decisions > 0 && data.push.rejected + data.push.dropped + data.push.capture_failed > 0);
  const unknown = $derived(data.actor === 'commander' && data.push === null);
</script>

{#if off}
  <section class="push-banner" aria-label="Notifications are off">
    <p><strong>Decision notifications are off for this phone.</strong> Decisions appear on this board, but no decision notification is sent because no enabled device can receive one. Comment notifications use their own setting.</p>
    <button type="button" onclick={companyInfo}>Enable notifications</button>
  </section>
{:else if failed}
  <section class="push-banner" aria-label="Notifications are failing">
    <p><strong>Decision notifications are failing.</strong> Decisions appear on this board, but sends are being rejected or dropped. Comment notifications use their own setting.</p>
    <button type="button" onclick={companyInfo}>Check notifications</button>
  </section>
{:else if unknown}
  <section class="push-banner" aria-label="Notification status unknown">
    <p><strong>Decision notification status could not be read.</strong> The board still lists decisions.</p>
    <button type="button" onclick={companyInfo}>Check notifications</button>
  </section>
{/if}

<style>
  .push-banner { max-width: 720px; margin: 8px 0; padding: 10px 12px; border-left: 6px solid var(--need); background: var(--need-bg); color: var(--need); display: grid; gap: 8px; font-size: var(--fs-body); }
  .push-banner p { margin: 0; }
  .push-banner button { justify-self: start; min-height: var(--tap); padding: 6px 12px; font-size: var(--fs-body); }
</style>
