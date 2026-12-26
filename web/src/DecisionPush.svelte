<script lang="ts">
  import { untrack } from 'svelte';
  import { pushBlock, pushDevice, readPushSettings, savePushSettings, type PushStatus } from './push';
  import type { Listing } from './workspace';
  import Notice from './Notice.svelte';
  let { data, pending, endpoint, token, root }: { data: Pick<Listing, 'push_decisions' | 'push_delivery'>; pending: boolean; endpoint: string; token: string; root: string } = $props();
  let device = '';
  let status = $state<PushStatus>();
  let block = $state('');
  let error = $state('');
  let busy = $state(false);
  let saved = $state(false);
  const checkDevice = $derived(pending || !data.push_decisions);
  const delivery = $derived(data.push_delivery);
  const problems = $derived([
    delivery?.retrying && `${delivery.retrying} retrying`,
    delivery?.uncertain && `${delivery.uncertain} unconfirmed`,
  ].filter(Boolean).join(' · '));
  const history = $derived([
    delivery?.rejected && `${delivery.rejected} rejected`,
    delivery?.dropped && `${delivery.dropped} dropped`,
    delivery?.uncertainExpired && `${delivery.uncertainExpired} expired unconfirmed`,
    delivery?.captureFailed && `${delivery.captureFailed} could not be queued`
  ].filter(Boolean).join(' · '));

  async function check() {
    if (!checkDevice || busy) return;
    busy = true;
    try {
      block = pushBlock();
      const id = pushDevice();
      if (id !== device) { device = id; status = undefined; saved = false; }
      status = await readPushSettings(endpoint, root, token, device);
      error = '';
      saved = false;
    } catch {
      if (!status) error = 'Could not check decision alerts on this device.';
    } finally { busy = false; }
  }
  $effect(() => { if (checkDevice) void untrack(check); });
  async function enable() {
    if (!status || busy) return;
    busy = true;
    error = '';
    try {
      const result = await savePushSettings(endpoint, root, token, device, { route: 'ac', decisions: true, comments: status.comments, registerOnly: true });
      if (result.route !== 'ac' || !result.decisions) throw new Error('Decision alert enrollment was not confirmed.');
      saved = true;
    } catch (cause) {
      block = pushBlock();
      error = cause instanceof Error ? cause.message : String(cause);
    } finally { busy = false; }
  }
</script>

<svelte:window onfocus={check} />
{#if problems}<Notice id="decision-push-problems" class="push-line">Workspace decision alerts · {problems}</Notice>{/if}
{#if checkDevice}
  {#if pending && history}<Notice id="decision-push-history" class="push-line">Workspace alert history · {history}</Notice>{/if}
  {#if saved && !block}
    <Notice id="decision-push-status" class="push-line">This device is set up for future decisions.</Notice>
  {:else}
    {#if data.push_decisions === 0}<p>No device has decision alerts enabled.</p>
    {:else if data.push_decisions == null || !delivery}<p>Workspace decision alert status is unknown.</p>{/if}
    {#if status?.transportError}<Notice id="decision-push-warning" class="push-line">{status.transportError}</Notice>
    {:else if status?.registered === false && status.route === 'off' && status.decisions}
      {#if !block}<button type="button" disabled={busy} onclick={enable}>Enable decision alerts on this device</button>
      {:else}<Notice id="decision-push-warning" class="push-line">{block}</Notice>{/if}
    {:else if status?.route === 'ac' && status.decisions}
      {#if block}<Notice id="decision-push-warning" class="push-line">{block}</Notice>
      {:else if status.subscriptionMissing}<Notice id="decision-push-warning" class="push-line">Decision alerts need a new subscription on this device. Re-enroll in Settings.</Notice>{/if}
    {/if}
    {#if error}<Notice id="decision-push-error" class="push-line">{error}</Notice>{/if}
  {/if}
{/if}

<style>
  p, :global(.push-line) { margin: 0; font-size: var(--fs-ui); overflow-wrap: anywhere; color: var(--dim); }
  button { min-height: var(--tap); padding: 0; background: transparent; color: var(--fg-muted); text-decoration: underline; text-underline-offset: .18em; }
</style>
