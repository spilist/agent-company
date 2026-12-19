import { test as base } from '@playwright/test';
import { Fixture, type FixtureSession } from './workspace-fixture.ts';

export { expect } from '@playwright/test';

export const test = base.extend<{ workspace: Fixture; workspaceSessions: readonly FixtureSession[] }>({
  workspaceSessions: [[], { option: true }],
  workspace: async ({ workspaceSessions }, use) => {
    const fixture = new Fixture();
    await fixture.start(workspaceSessions);
    try { await use(fixture); } finally { await fixture.close(); }
  },
});
