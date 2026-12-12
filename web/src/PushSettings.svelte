<script lang="ts">
  import { onMount } from 'svelte';
  import { enrollOverlord, forgetPushDevice, pushDevice, readPushSettings, savePushSettings, type PushRoute, type PushSettings, type PushStatus } from './push';
  let { endpoint, root, token, overlord }: { endpoint: string; root: string; token: string; overlord?: string } = $props();
  let device = $state('');
  let settings = $state<PushSettings>({ route: 'off', decisions: true, comments: true });
  let delivery = $state<PushStatus['delivery']>();
  let subscriptionMissing = $state(false);
  let transportError = $state('');
  let busy = $state(true);
  let error = $state('');
  let notice = $state('');
  onMount(() => {
    void (async () => {
      try { device = pushDevice(); const status = await readPushSettings(endpoint, token, device); settings = { route: status.route, decisions: status.decisions, comments: status.comments }; delivery = status.delivery; subscriptionMissing = !!status.subscriptionMissing; transportError = status.transportError ?? '';  }
      catch (cause) { error = cause instanceof Error ? cause.message : String(cause); }
      finally { busy = false; }
    })();
  });
  async function save(next: PushSettings) {
    busy = true; error = ''; notice = '';
    try {
      if (!device) device = pushDevice();
      if (next.route === 'overlord' && settings.route !== 'overlord') {
        if (!overlord) throw new Error('Overlord is not configured for enrollment.');
        const destination = await enrollOverlord(overlord);
        settings = await savePushSettings(endpoint, root, token, device, next, destination);
        notice = 'Notification settings saved for this device.';
        return;
      }
      settings = await savePushSettings(endpoint, root, token, device, next);
      if (next.route === 'ac') subscriptionMissing = false;
      notice = 'Notification settings saved for this device.';
    } catch (cause) { error = cause instanceof Error ? cause.message : String(cause); }
    finally { busy = false; }
  }
  async function forget() {
    if (!device) return;
    busy = true; error = ''; notice = '';
    try {
      await forgetPushDevice(endpoint, root, token, device);
      device = '';
      settings = { route: 'off', decisions: true, comments: true };
      subscriptionMissing = false;
      notice = 'This device was forgotten.';
    } catch (cause) { error = cause instanceof Error ? cause.message : String(cause); }
    finally { busy = false; }
  }
</script>

<section aria-label="Notifications" aria-busy={busy}>
  <h3>Notifications</h3>
  <p>Choose how this device receives Agent Company notifications. On iPhone or iPad, add this page to your Home Screen, open it there, then choose Agent Company and allow notifications.</p>
  <label>Delivery
    <select aria-label="Notification delivery" value={settings.route} disabled={busy} onchange={event => { const route = event.currentTarget.value as PushRoute; event.currentTarget.value = settings.route; void save({ ...settings, route }); }}>
      <option value="off">Off</option>
      <option value="ac">Agent Company</option>
      <option value="overlord">Overlord</option>
    </select>
  </label>
  <label><input type="checkbox" checked={settings.decisions} disabled={busy} onchange={event => { const decisions = event.currentTarget.checked; event.currentTarget.checked = settings.decisions; void save({ ...settings, decisions }); }} /> Decisions waiting for me</label>
  <label><input type="checkbox" checked={settings.comments} disabled={busy} onchange={event => { const comments = event.currentTarget.checked; event.currentTarget.checked = settings.comments; void save({ ...settings, comments }); }} /> New agent comments on unfinished post-its</label>
  {#if transportError}<p role="alert">Notification storage could not be read: {transportError}. Check the server and retry.</p>{/if}
  {#if subscriptionMissing}<p role="alert">This device's Agent Company subscription is missing.</p><button type="button" disabled={busy} onclick={() => void save({ ...settings, route: 'ac' })}>Re-enroll this device</button>{/if}
  {#if delivery}
    <p>On this device: {delivery.retrying} notifications are retrying; {delivery.uncertain} may have been delivered and will not be retried automatically. Check the conversations for updates.</p>
    <p>Across the workspace: {delivery.rejected} notifications were rejected, {delivery.dropped} were dropped, and {delivery.uncertainExpired} uncertain notifications were removed before confirmation, and {delivery.captureFailed} events could not be captured.</p>
  {/if}
  <button type="button" disabled={busy || !device} onclick={forget}>Forget this device</button>
  <p>Choosing Overlord opens enrollment there. The route changes only after enrollment succeeds.</p>
  {#if error}<p role="alert">{error}</p>{/if}
  {#if notice}<p role="status">{notice}</p>{/if}
</section>

<style>
  section label { display: block; margin: var(--g3) 0; font-size: var(--fs-body); }
  section p { font-size: var(--fs-body); overflow-wrap: anywhere; }
</style>
