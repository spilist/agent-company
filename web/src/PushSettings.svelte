<script lang="ts">
  import { onMount } from 'svelte';
  import { enrollOverlord, forgetPushDevice, pushDevice, readPushSettings, savePushSettings, type PushRoute, type PushSettings, type PushStatus } from './push';
  import Notice from './Notice.svelte';
  import SettingRow from './SettingRow.svelte';
  let { endpoint, root, token, overlord }: { endpoint: string; root: string; token: string; overlord?: string } = $props();
  let device = $state('');
  let settings = $state<PushSettings>({ route: 'off', decisions: true, comments: true });
  let delivery = $state<PushStatus['delivery']>();
  let subscriptionMissing = $state(false);
  let transportError = $state('');
  let read = $state(false), busy = $state(true);
  let error = $state('');
  let notice = $state('');
  let noticeRevision = $state(0);
  async function load() {
    read = false;
    try { device = pushDevice(); const status = await readPushSettings(endpoint, root, token, device); settings = { route: status.route, decisions: status.decisions, comments: status.comments }; delivery = status.delivery; subscriptionMissing = !!status.subscriptionMissing; transportError = status.transportError ?? ''; read = true; }
    catch (cause) { error ||= cause instanceof Error ? cause.message : String(cause); }
    finally { busy = false; }
  }
  onMount(() => void load());
  async function save(next: PushSettings) {
    busy = true; error = ''; notice = '';
    try {
      if (!device) device = pushDevice();
      if (next.route === 'overlord' && settings.route !== 'overlord') {
        if (!overlord) throw new Error('Overlord is not configured for enrollment.');
        const destination = await enrollOverlord(overlord);
        settings = await savePushSettings(endpoint, root, token, device, next, destination);
      } else {
        settings = await savePushSettings(endpoint, root, token, device, next);
        transportError = '';
      }
      if (next.route === 'ac') subscriptionMissing = false;
      notice = 'Notification settings saved for this device.';
      noticeRevision += 1;
    } catch (cause) { error = cause instanceof Error ? cause.message : String(cause); await load(); }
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
    } catch (cause) { error = cause instanceof Error ? cause.message : String(cause); await load(); }
    finally { busy = false; }
  }
</script>

<section aria-label="Notifications" aria-busy={busy}>
  <SettingRow title="Decision alerts" saving={busy && read} said={read ? 'For this device. On iPhone or iPad, first add this page to the Home Screen.' : busy ? 'Reading…' : 'Not read yet.'}>
    <select aria-label="Notification delivery" value={read ? settings.route : ''} disabled={busy || !read} onchange={event => { const route = event.currentTarget.value as PushRoute; event.currentTarget.value = read ? settings.route : ''; void save({ ...settings, route }); }}>
      {#if !read}<option value="" disabled>–</option>{/if}
      <option value="off">Off</option>
      <option value="ac">Agent Company</option>
      <option value="overlord">Overlord</option>
    </select>
  </SettingRow>
  <SettingRow title="Decisions waiting for me"><button type="button" role="switch" aria-label="Decisions waiting for me" aria-checked={read && settings.decisions} disabled={busy || !read} onclick={() => void save({ ...settings, decisions: !settings.decisions })}>{!read ? '–' : settings.decisions ? 'On' : 'Off'}</button></SettingRow>
  {#if transportError}<Notice id="push-transport-error">Notification storage could not be read: {transportError}. Check the server and retry.</Notice>{/if}
  {#if subscriptionMissing}<Notice id="push-subscription-missing">This device's Agent Company subscription is missing.</Notice><button type="button" disabled={busy} onclick={() => void save({ ...settings, route: 'ac' })}>Re-enroll this device</button>{/if}
  {#if device}<SettingRow title="Alert registration"><button type="button" disabled={busy || !read} onclick={forget}>Forget this device</button></SettingRow>{/if}
  {#if error}<Notice id="push-save-error">{error}</Notice>{/if}
  {#if notice}<Notice id="push-notice" revision={noticeRevision} onclear={() => notice = ''}>{notice}</Notice>{/if}
  {#if delivery}<details><summary>Alert delivery record</summary>
    <p>On this device: {delivery.retrying} notifications are retrying; {delivery.uncertain} may have been delivered and will not be retried automatically. Check the conversations for updates.</p>
    <Notice id="push-delivery-summary">Across the workspace: {delivery.rejected} notifications were rejected, {delivery.dropped} were dropped, and {delivery.uncertainExpired} uncertain notifications were removed before confirmation, and {delivery.captureFailed} events could not be captured.</Notice>
  </details>{/if}
</section>
