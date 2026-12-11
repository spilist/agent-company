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

test('another writer makes the open form stale and the save is refused', async ({ page }) => {
  const fixture = new Fixture();
  try {
    await fixture.start();
    await fixture.connect(page);
    await openSettings(page);
    // The ticket writes behind the form's back.
    await fixture.apply('commander', { operation: 'seat_loop', enabled: true, skip: ['muse'], reason: 'From elsewhere', expected: 0 });
    const form = await seatForm(page);
    await form.getByLabel('Reason').fill('Stale tab');
    await form.getByRole('button', { name: 'Save seat loop' }).click();
    // The server refuses; the switch stays as written.
    await expect(page.getByText(/changed since this page loaded/)).toBeVisible();
    const state = fixture.show();
    expect(state.seat).toMatchObject({ enabled: true, skip: ['muse'], version: 1 });
  } finally {
    await fixture.close();
  }
});
