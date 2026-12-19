<script lang="ts">
  import { onMount } from 'svelte';
  import { enrollOverlord, forgetPushDevice, pushDevice, readPushSettings, savePushSettings, type PushRoute, type PushSettings, type PushStatus } from './push';
  import Notice from './Notice.svelte';
  let { endpoint, root, token, overlord }: { endpoint: string; root: string; token: string; overlord?: string } = $props();
  let device = $state('');
  let settings = $state<PushSettings>({ route: 'off', decisions: true, comments: true });
  let delivery = $state<PushStatus['delivery']>();
  let subscriptionMissing = $state(false);
  let transportError = $state('');
  let busy = $state(true);
  let error = $state('');
  let notice = $state('');
  let noticeRevision = $state(0);
  onMount(() => {
    void (async () => {
      try { device = pushDevice(); const status = await readPushSettings(endpoint, root, token, device); settings = { route: status.route, decisions: status.decisions, comments: status.comments }; delivery = status.delivery; subscriptionMissing = !!status.subscriptionMissing; transportError = status.transportError ?? '';  }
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
        noticeRevision += 1;
        return;
      }
      settings = await savePushSettings(endpoint, root, token, device, next);
      transportError = '';
      if (next.route === 'ac') subscriptionMissing = false;
      notice = 'Notification settings saved for this device.';
      noticeRevision += 1;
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
      noticeRevision += 1;
    } catch (cause) { error = cause instanceof Error ? cause.message : String(cause); }
    finally { busy = false; }
  }
</script>

<section aria-label="Notifications" aria-busy={busy}>
  <h3>Notifications</h3>
  <p>Choose how this device receives new decisions. Agent Company sends no alerts for comments, reports or waits. On iPhone or iPad, add this page to your Home Screen, open it there, then choose Agent Company and allow notifications.</p>
  <label>Delivery
    <select aria-label="Notification delivery" value={settings.route} disabled={busy} onchange={event => { const route = event.currentTarget.value as PushRoute; event.currentTarget.value = settings.route; void save({ ...settings, route }); }}>
      <option value="off">Off</option>
      <option value="ac">Agent Company</option>
      <option value="overlord">Overlord</option>
    </select>
  </label>
  <label><input type="checkbox" checked={settings.decisions} disabled={busy} onchange={event => { const decisions = event.currentTarget.checked; event.currentTarget.checked = settings.decisions; void save({ ...settings, decisions }); }} /> Decisions waiting for me</label>
  {#if transportError}<Notice id="push-transport-error" class="push-settings-line">Notification storage could not be read: {transportError}. Check the server and retry.</Notice>{/if}
  {#if subscriptionMissing}<Notice id="push-subscription-missing" class="push-settings-line">This device's Agent Company subscription is missing.</Notice><button type="button" disabled={busy} onclick={() => void save({ ...settings, route: 'ac' })}>Re-enroll this device</button>{/if}
  {#if delivery}
    <p>On this device: {delivery.retrying} notifications are retrying; {delivery.uncertain} may have been delivered and will not be retried automatically. Check the conversations for updates.</p>
    <Notice id="push-delivery-summary" class="push-settings-line">Across the workspace: {delivery.rejected} notifications were rejected, {delivery.dropped} were dropped, and {delivery.uncertainExpired} uncertain notifications were removed before confirmation, and {delivery.captureFailed} events could not be captured.</Notice>
  {/if}
  <button type="button" disabled={busy || !device} onclick={forget}>Forget this device</button>
  <p>Choosing Overlord opens enrollment there. The route changes only after enrollment succeeds.</p>
  {#if error}<Notice id="push-save-error" class="push-settings-line">{error}</Notice>{/if}
  {#if notice}<Notice id="push-notice" class="push-settings-line" revision={noticeRevision} onclear={() => notice = ''}>{notice}</Notice>{/if}
</section>

<style>
  section label { display: block; margin: var(--g3) 0; font-size: var(--fs-body); }
  section p { font-size: var(--fs-body); overflow-wrap: anywhere; }
  section :global(.push-settings-line) { font-size: var(--fs-body); overflow-wrap: anywhere; }
</style>
