<script lang="ts">
  import { untrack } from 'svelte';
  import { pushBlock, pushDevice, readPushSettings, savePushSettings, type PushStatus } from './push';
  import type { Listing } from './workspace';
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
    saved = false;
    busy = true;
    try {
      block = pushBlock();
      device = pushDevice();
      status = await readPushSettings(endpoint, root, token, device);
      error = '';
    } catch {
      status = undefined;
      error = 'Could not check decision alerts on this device.';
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
{#if problems}<p>Workspace decision alerts · {problems}</p>{/if}
{#if checkDevice}
  {#if pending && history}<p>Workspace alert history · {history}</p>{/if}
  {#if saved}
    <p role="status">This device is set up for future decisions.</p>
  {:else}
    {#if data.push_decisions === 0}<p>No device has decision alerts enabled.</p>
    {:else if data.push_decisions == null || !delivery}<p>Workspace decision alert status is unknown.</p>{/if}
    {#if status?.transportError}<p>{status.transportError}</p>
    {:else if status?.registered === false && status.route === 'off' && status.decisions}
      {#if !block}<button type="button" disabled={busy} onclick={enable}>Enable decision alerts on this device</button>
      {:else}<p>{block}</p>{/if}
    {:else if status?.route === 'ac' && status.decisions}
      {#if block}<p>{block}</p>
      {:else if status.subscriptionMissing}<p>Decision alerts need a new subscription on this device. Re-enroll in Settings.</p>{/if}
    {/if}
    {#if error}<p role="alert">{error}</p>{/if}
  {/if}
{/if}

<style>
  p { margin: 0; font-size: var(--fs-ui); overflow-wrap: anywhere; color: var(--dim); }
  button { min-height: var(--tap); padding: 0; background: transparent; color: var(--fg-muted); text-decoration: underline; text-underline-offset: .18em; }
</style>
