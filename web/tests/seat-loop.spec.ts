import { expect, test, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';

async function seatForm(page: Page) {
  return page.locator('form', { has: page.getByRole('button', { name: 'Save seat loop' }) });
}

async function openSettings(page: Page) {
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Seat loop' })).toBeVisible();
}

function seatHead(page: Page) {
  return page.locator('h3', { hasText: 'Seat loop' }).locator('xpath=following-sibling::p[1]');
}

test('commander turns the seat loop on with a skip list, then off again', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.connect(page);
    await openSettings(page);
    const form = await seatForm(page);
    // Initially off (nothing stored means off).
    await expect(seatHead(page)).toContainText(/^Off/);
    await form.getByLabel('On', { exact: true }).check();
    await form.getByLabel('Skip CLIs (comma separated)').fill('muse');
    await form.getByLabel('Reason').fill('Browser fixture');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 1 });
    // Off again, against the version just written.
    await form.getByLabel('On', { exact: true }).uncheck();
    await form.getByLabel('Skip CLIs (comma separated)').fill('');
    await form.getByLabel('Reason').fill('Browser fixture off');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/^Off/);
    const off = fixture.show();
    expect(off.seat).toMatchObject({ enabled: false, version: 2 });
  } finally {
    await fixture.close();
  }
});


test('another writer updates the open form and the save applies on top of it', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.connect(page);
    await openSettings(page);
    // The writer updates behind the form's back before the edit.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From elsewhere', expected: 0 });
    await expect(seatHead(page)).toContainText(/On, skipping muse/, { timeout: 15000 });
    const form = await seatForm(page);
    await expect(form.getByLabel('On', { exact: true })).toBeChecked();
    await form.getByLabel('Reason').fill('On top of latest');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/On, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 2 });
  } finally {
    await fixture.close();
  }
});

test('an idle tab loaded while On keeps Off after editing only the skip list', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'On first', expected: 0 });
    await fixture.connect(page);
    await openSettings(page);
    await expect(seatHead(page)).toContainText(/^On/);
    // Another device turns it off; this tab receives the new state.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: false, skip: [], reason: 'Off from phone', expected: 1 });
    await expect(seatHead(page)).toContainText(/^Off/, { timeout: 15000 });
    const form = await seatForm(page);
    await expect(form.getByLabel('On', { exact: true })).not.toBeChecked();
    await form.getByLabel('Skip CLIs (comma separated)').fill('muse');
    await form.getByLabel('Reason').fill('Only wanted to skip muse');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    await expect(seatHead(page)).toContainText(/^Off, skipping muse/);
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: false, skip: ['muse'], version: 3 });
  } finally {
    await fixture.close();
  }
});

test('an edit started before another writer saves is refused and keeps the other change', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: [], reason: 'On first', expected: 0 });
    await fixture.connect(page);
    await openSettings(page);
    await expect(seatHead(page)).toContainText(/^On/);
    const form = await seatForm(page);
    // This tab starts editing: On turns dirty at version 1.
    await form.getByLabel('On', { exact: true }).uncheck();
    await form.getByLabel('Reason').fill('Turn it off from here');
    // Another device saves On with a skip while this tab is dirty.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From phone', expected: 1 });
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    // The save with the stale revision is refused; the other change stands.
    await expect(seatHead(page)).toContainText(/On, skipping muse/, { timeout: 15000 });
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 2 });
  } finally {
    await fixture.close();
  }
});
