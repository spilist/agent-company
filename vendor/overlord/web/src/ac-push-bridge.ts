// Connect one Overlord subscription to the already open Agent Company page.
// Only the configured Agent Company origin receives an endpoint; the fragment
// carries a nonce, never an origin chosen by the page that opened this window.
import { api, errorMessage, record } from './protocol';
import { enablePush } from './push';

export function offerAcPushEnrollment(): void {
  const match = /^#ac-push-enroll=([a-f0-9]{64})$/u.exec(location.hash);
  if (!match || !window.opener) return;
  const nonce = match[1];
  if (!nonce) return;
  history.replaceState(history.state, '', location.pathname + location.search);
  showEnrollment(nonce);
}

function showEnrollment(nonce: string): void {
  const dialog = document.createElement('dialog');
  const abort = new AbortController();
  dialog.setAttribute('aria-label', 'Connect Agent Company notifications');
  const heading = document.createElement('h2');
  heading.textContent = 'Connect Agent Company notifications';
  const description = document.createElement('p');
  description.textContent = 'Use this device’s Overlord subscription for Agent Company notifications.';
  const status = document.createElement('p');
  status.setAttribute('role', 'status');
  const connect = document.createElement('button');
  connect.textContent = 'Connect notifications';
  connect.disabled = true;
  let origin = '';
  configureOrigin(connect, status, (configured) => {
    origin = configured;
  });
  const cancel = document.createElement('button');
  cancel.textContent = 'Cancel';
  cancel.addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', () => {
    abort.abort();
    dialog.remove();
  });
  connect.addEventListener('click', () => connectOnClick(nonce, origin, abort.signal, { status, connect, cancel }));
  dialog.append(heading, description, status, connect, cancel);
  document.body.append(dialog);
  dialog.showModal();
}

function configureOrigin(connect: HTMLButtonElement, status: HTMLElement, save: (origin: string) => void): void {
  void trustedOrigin()
    .then((origin) => {
      save(origin);
      connect.disabled = false;
    })
    .catch((error: unknown) => {
      status.textContent = errorMessage(error);
    });
}

function connectOnClick(
  nonce: string,
  origin: string,
  signal: AbortSignal,
  { status, connect, cancel }: { status: HTMLElement; connect: HTMLButtonElement; cancel: HTMLButtonElement },
): void {
  connect.disabled = true;
  // Call enablePush directly in the click handler so the browser sees the
  // user gesture when it asks for notification permission.
  const enabled = enablePush();
  void connectSubscription(nonce, origin, enabled, signal)
    .then(() => {
      status.textContent = 'Connected. Return to Agent Company to finish.';
      connect.remove();
      cancel.textContent = 'Close';
    })
    .catch((error: unknown) => {
      status.textContent = errorMessage(error);
      connect.disabled = false;
    });
}

async function trustedOrigin(): Promise<string> {
  // The API is same-origin and its value is set by the daemon operator. An
  // arbitrary opener cannot make the browser post this endpoint to itself.
  const origin = record(await api('', '/api/push/external-origin'))['origin'];
  if (typeof origin !== 'string' || !origin || new URL(origin).origin !== origin) {
    throw new Error('Agent Company notification origin is not configured.');
  }
  return origin;
}

async function connectSubscription(
  nonce: string,
  origin: string,
  enabled: ReturnType<typeof enablePush>,
  signal: AbortSignal,
): Promise<void> {
  if ((await enabled) !== 'subscribed') throw new Error('Overlord notifications were not enabled on this device.');
  const registration = await navigator.serviceWorker.getRegistration('/sw.js');
  const subscription = await registration?.pushManager.getSubscription();
  if (signal.aborted || !subscription || !window.opener || window.opener.closed)
    throw new Error('Return to Agent Company and try connecting again.');
  window.opener.postMessage({ type: 'ac-push-enrollment', nonce, endpoint: subscription.endpoint }, origin);
}
