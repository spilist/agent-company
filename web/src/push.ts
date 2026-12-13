/** Per-device notification settings. The server chooses a single destination for each device. */
export type PushRoute = 'off' | 'ac' | 'overlord';
export type PushSettings = { route: PushRoute; decisions: boolean; comments: boolean };
export type PushStatus = PushSettings & { registered?: boolean; delivery?: { dropped: number; uncertainExpired: number; rejected: number; captureFailed: number; uncertain: number; retrying: number }; subscriptionMissing?: boolean; transportError?: string };
type Subscription = { endpoint: string; p256dh: string; auth: string };

const DEVICE_KEY = 'ac.push.device';
export function pushDevice(): string {
  let device = localStorage.getItem(DEVICE_KEY);
  if (!device) { device = crypto.randomUUID(); localStorage.setItem(DEVICE_KEY, device); }
  return device;
}

async function request<T>(url: string, token: string, method = 'GET', body?: unknown): Promise<T> {
  const response = await fetch(url, {
    method, headers: { Authorization: `Bearer ${token}`, ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const result: unknown = await response.json().catch(() => ({}));
  if (!response.ok) {
    const error = typeof result === 'object' && result !== null && 'error' in result ? String(result.error) : `HTTP ${response.status}`;
    throw new Error(error);
  }
  return result as T;
}

export async function readPushSettings(endpoint: string, root: string, token: string, device: string): Promise<PushStatus> {
  const status = await request<PushStatus>(`${endpoint}/push/settings/${encodeURIComponent(device)}`, token);
  if (status.route === 'ac' && !status.transportError && !status.subscriptionMissing && !pushBlock()) {
    try {
      const scope = new URL(`${root.replace(/\/$/, '')}/`, location.origin).href;
      const registration = await navigator.serviceWorker.getRegistration(scope);
      status.subscriptionMissing = registration?.scope !== scope || !await registration.pushManager.getSubscription();
    } catch { status.transportError = 'Could not check the subscription in this browser.'; }
  }
  return status;
}

export async function forgetPushDevice(endpoint: string, root: string, token: string, device: string): Promise<void> {
  await request(`${endpoint}/push/settings/${encodeURIComponent(device)}`, token, 'DELETE');
  if (localStorage.getItem(DEVICE_KEY) === device) localStorage.removeItem(DEVICE_KEY);
  try {
    const registration = await navigator.serviceWorker?.getRegistration(`${root.replace(/\/$/, '')}/`);
    const subscription = await registration?.pushManager.getSubscription();
    await subscription?.unsubscribe();
  } catch { /* The server has already forgotten this device. */ }
}

function decodeKey(value: string): Uint8Array<ArrayBuffer> {
  const raw = atob(value.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - value.length % 4) % 4));
  return Uint8Array.from(raw, char => char.charCodeAt(0));
}
function encodeKey(value: ArrayBuffer | null): string {
  if (!value) throw new Error('The browser did not provide a push encryption key.');
  return btoa(String.fromCharCode(...new Uint8Array(value))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}
export function pushBlock(): string {
  if (/iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1)) {
    if (!matchMedia('(display-mode: standalone)').matches && !(navigator as Navigator & { standalone?: boolean }).standalone)
      return 'Add this page to your Home Screen and open it there to enable decision alerts.';
  }
  if (!('serviceWorker' in navigator) || !('PushManager' in window) || !('Notification' in window)) return 'Push notifications are not supported in this browser.';
  if (Notification.permission === 'denied') return 'Allow notifications in your browser settings to receive decision alerts.';
  return '';
}
async function subscribe(endpoint: string, root: string, token: string, registerOnly = false): Promise<Subscription> {
  const block = pushBlock();
  if (block) throw new Error(block);
  const permission = await Notification.requestPermission();
  if (permission !== 'granted') throw new Error('Notification permission was not granted.');
  const { publicKey } = await request<{ publicKey: string }>(`${endpoint}/push/vapid`, token);
  if (!publicKey) throw new Error('The notification server has no public key.');
  const base = `${root.replace(/\/$/, '')}/`;
  const registration = await navigator.serviceWorker.register(`${base}sw.js`, { scope: base });
  if (!registration.active) await navigator.serviceWorker.ready;
  const key = decodeKey(publicKey);
  let subscription = await registration.pushManager.getSubscription();
  if (subscription) {
    const previous = subscription.options.applicationServerKey;
    const bytes = previous ? new Uint8Array(previous) : new Uint8Array();
    if (bytes.length !== key.length || bytes.some((byte, index) => byte !== key[index])) {
      if (registerOnly) throw new Error('This browser already has a different subscription. Review it in Settings.');
      if (!await subscription.unsubscribe()) throw new Error('The old subscription could not be replaced.');
      subscription = null;
    }
  }
  subscription ??= await registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
  return { endpoint: subscription.endpoint, p256dh: encodeKey(subscription.getKey('p256dh')), auth: encodeKey(subscription.getKey('auth')) };
}
export async function savePushSettings(endpoint: string, root: string, token: string, device: string, settings: PushSettings & { registerOnly?: boolean }, overlordEndpoint?: string): Promise<PushSettings> {
  const subscription = settings.route === 'ac' ? await subscribe(endpoint, root, token, settings.registerOnly) : undefined;
  return request(`${endpoint}/push/settings/${encodeURIComponent(device)}`, token, 'PUT', { ...settings, ...(subscription ? { subscription } : {}), ...(overlordEndpoint ? { overlordEndpoint } : {}) });
}
/** Opens synchronously while the user gesture is active; only the selected Overlord window may reply. */
export function enrollOverlord(overlord: string): Promise<string> {
  const origin = new URL(overlord).origin;
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  const nonce = Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
  const url = new URL('/', origin);
  url.hash = `ac-push-enroll=${nonce}`;
  const popup = window.open(url.href, '_blank', 'popup,width=500,height=600');
  if (!popup) return Promise.reject(new Error('The browser blocked the Overlord enrollment window.'));
  return new Promise((resolve, reject) => {
    const timer = window.setTimeout(() => finish(new Error('Overlord enrollment timed out.')), 120000);
    function finish(error?: Error, endpoint?: string) {
      window.clearTimeout(timer);
      window.removeEventListener('message', receive);
      if (error) reject(error); else resolve(endpoint!);
    }
    function receive(event: MessageEvent) {
      if (event.origin !== origin || event.source !== popup || !event.data || event.data.type !== 'ac-push-enrollment' || event.data.nonce !== nonce) return;
      const endpoint = event.data.endpoint;
      if (typeof endpoint !== 'string' || !endpoint.startsWith('https://') || endpoint.length > 2048) { finish(new Error('Overlord returned an invalid subscription.')); return; }
      finish(undefined, endpoint);
    }
    window.addEventListener('message', receive);
  });
}
