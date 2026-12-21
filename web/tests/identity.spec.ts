import { test, expect, type Page, type Route } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { workspaceAccessKey } from '../src/workspace.ts';

// The access key form is for a clear refusal only: a slow, restarting or unreachable controller is asked again.
type Answer = (route: Route) => Promise<unknown>;
const silent: Answer = () => new Promise(() => {}); // Never answers: the page's own time limit ends it.
const refusedConnection: Answer = route => route.abort('connectionrefused');
const badGateway: Answer = route => route.fulfill({ status: 502, body: 'Bad Gateway' });

/** Records whether the form was ever drawn, not only whether it is drawn now. */
async function watchForm(page: Page) {
  await page.addInitScript(() => { new MutationObserver(() => { if (document.querySelector('.welcome')) document.documentElement.dataset.asked = 'yes'; }).observe(document, { childList: true, subtree: true }); });
  return () => page.locator('html').getAttribute('data-asked');
}

/** Gives each answer in turn and the last one from then on. */
async function answers(page: Page, path: string, sequence: Answer[]) {
  const asked = { count: 0 };
  await page.route(path, route => sequence[Math.min(asked.count++, sequence.length - 1)]!(route));
  return asked;
}

const connecting = (page: Page) => page.getByText(/Connecting to the workspace… retrying/);
const board = (page: Page) => page.getByRole('textbox', { name: 'New request', exact: true });
const key = (page: Page) => page.getByLabel('Access key', { exact: true });

for (const size of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) {
  test(`${size.width}px: an identity read that times out, is refused a connection or gets 502 is asked again without ever drawing the key form`, async ({ page }, info) => {
    test.slow();
    const f = new Fixture();
    try {
      await f.start();
      await page.setViewportSize(size);
      const form = await watchForm(page);
      const offered: Answer = route => route.fulfill({ json: { credential: f.token } });
      const asked = await answers(page, '**/api/identity', [silent, refusedConnection, badGateway, offered]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(connecting(page)).toBeVisible({ timeout: 15000 });
      await page.screenshot({ path: info.outputPath(`connecting-${size.width}.png`) });
      await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
      expect(asked.count).toBe(4);
      expect(await form()).toBeNull();
      await expect(connecting(page)).toHaveCount(0);
    } finally { await page.unrouteAll({ behavior: 'ignoreErrors' }); await f.close(); } // The silent answer never settles.
  });
}

test('an identity answer slower than five seconds still signs in on the first ask', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const form = await watchForm(page);
    const asked = await answers(page, '**/api/identity', [async route => { await new Promise(done => setTimeout(done, 7000)); await route.fulfill({ json: { credential: f.token } }); }]);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
    expect(asked.count).toBe(1);
    expect(await form()).toBeNull();
  } finally { await f.closeRouted(page); }
});

test('a stored key whose first board reads get 502 keeps connecting and opens without the key form', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.setViewportSize({ width: 390, height: 844 });
    const form = await watchForm(page);
    await page.addInitScript(([name, value]) => sessionStorage.setItem(name!, value!), [workspaceAccessKey, f.token]);
    await answers(page, '**/api/state', [badGateway, badGateway, route => route.continue()]);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(connecting(page)).toBeVisible();
    await expect(page.getByText('Workspace unavailable (502).')).toHaveCount(1); // Said once, beside the skeleton.
    await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
    expect(await form()).toBeNull();
  } finally { await f.closeRouted(page); }
});

test('a stored key the server rejects is replaced by the identity once it answers, without the key form', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    const form = await watchForm(page);
    await page.addInitScript(([name, value]) => { if (!sessionStorage.getItem(name!)) sessionStorage.setItem(name!, value!); }, [workspaceAccessKey, '0'.repeat(64)]);
    const asked = await answers(page, '**/api/identity', [badGateway, refusedConnection, route => route.fulfill({ json: { credential: f.token } })]);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(connecting(page)).toBeVisible();
    await expect(page.getByText('The access key was not accepted.')).toHaveCount(0);
    await expect(page.locator('main.workspace')).toBeVisible({ timeout: 20000 });
    expect(asked.count).toBe(3);
    expect(await form()).toBeNull();
  } finally { await f.closeRouted(page); }
});

test('a key rejected while the board is shown can be re-asked with Reconnect', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.clock.install();
    const form = await watchForm(page);
    const offered: Answer = route => route.fulfill({ json: { credential: f.token } });
    const asked = await answers(page, '**/api/identity', [offered, badGateway, offered]);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(board(page)).toBeVisible();
    await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }), { times: 1 });
    await page.clock.runFor(3000);
    const notice = page.locator('[data-notice="workspace-disconnected"], [data-notice="workspace-error"]');
    await expect.poll(() => asked.count).toBe(2);
    await page.clock.pauseAt(await page.evaluate(() => Date.now()) + 1000); // Only the button asks from here on.
    await expect(notice).toContainText('The workspace has not answered yet.');
    await notice.getByRole('button', { name: 'Reconnect', exact: true }).click();
    await expect(notice).toHaveCount(0);
    expect(asked.count).toBe(3);
    expect(await form()).toBeNull();
  } finally { await f.closeRouted(page); }
});

for (const status of [404, 403]) {
  test(`an identity answered ${status} asks for a key and is not asked again`, async ({ page }) => {
    const f = new Fixture();
    try {
      await f.start();
      await page.clock.install();
      const asked = await answers(page, '**/api/identity', [route => route.fulfill({ status, json: { error: 'No.' } })]);
      await page.goto(`${f.origin}/agent-company/`);
      await expect(key(page)).toBeVisible();
      await page.clock.runFor(10000);
      await expect(key(page)).toBeVisible();
      expect(asked.count).toBe(1);
    } finally { await f.closeRouted(page); }
  });
}

test('Disconnect stays disconnected although the identity would sign in', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.clock.install();
    const asked = await answers(page, '**/api/identity', [route => route.fulfill({ json: { credential: f.token } })]);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(board(page)).toBeVisible();
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    await expect(key(page)).toBeVisible();
    await page.evaluate(() => window.dispatchEvent(new Event('online')));
    await page.clock.runFor(10000);
    await expect(key(page)).toBeVisible();
    expect(asked.count).toBe(1);
  } finally { await f.closeRouted(page); }
});

test('an identity reply that arrives after Disconnect does not sign back in', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.clock.install();
    const offered: Answer = route => route.fulfill({ json: { credential: f.token } });
    const held = Promise.withResolvers<void>();
    const asked = await answers(page, '**/api/identity', [offered, async route => { await held.promise; await offered(route); }]);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(board(page)).toBeVisible();
    await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }), { times: 1 });
    await page.clock.runFor(3000);
    await expect.poll(() => asked.count).toBe(2);
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    const replied = page.waitForResponse('**/api/identity');
    held.resolve();
    await (await replied).finished();
    // A discarded reply stores no key; an accepted one does so at once.
    await page.evaluate(() => new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done))));
    await page.clock.runFor(10000);
    expect(await page.evaluate(name => sessionStorage.getItem(name), workspaceAccessKey)).toBeNull();
    await expect(key(page)).toBeVisible();
  } finally { await f.closeRouted(page); }
});

test('an offered credential the board keeps rejecting is asked again only on a wake', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.clock.install();
    const form = await watchForm(page);
    const asked = await answers(page, '**/api/identity', [route => route.fulfill({ json: { credential: f.token } })]);
    await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }));
    await page.goto(`${f.origin}/agent-company/`);
    await expect.poll(() => asked.count).toBe(1);
    await page.waitForTimeout(1000); // Real time: an unbounded loop asks many times over.
    expect(asked.count).toBe(1);
    await page.clock.runFor(3000);
    await expect.poll(() => asked.count).toBe(2);
    expect(await form()).toBeNull();
  } finally { await f.closeRouted(page); }
});

test('a key form over a board once shown offers no Reconnect that cannot act', async ({ page }) => {
  const f = new Fixture();
  try {
    await f.start();
    await page.clock.install();
    await answers(page, '**/api/identity', [route => route.fulfill({ json: { credential: f.token } }), route => route.fulfill({ status: 404 })]);
    await page.goto(`${f.origin}/agent-company/`);
    await expect(board(page)).toBeVisible();
    await page.route('**/api/state', route => route.fulfill({ status: 401, json: { error: 'The access key was not accepted.' } }));
    await page.clock.runFor(3000);
    await expect(key(page)).toBeVisible();
    await expect(page.locator('[data-notice="workspace-disconnected"]')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Reconnect', exact: true })).toHaveCount(0);
  } finally { await f.closeRouted(page); }
});
