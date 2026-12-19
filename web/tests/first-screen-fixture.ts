import type { Page } from '@playwright/test';
import type { Fixture } from './workspace-fixture.ts';

export async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = (await f.state()).comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: (await f.thread(thread)).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = async (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: (await f.thread(thread)).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  await work('Observe the journey', '1. The failed caller is kept.\n2. The cause is named.');
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  return work;
}

export async function submitReport(f: Fixture, work: Awaited<ReturnType<typeof company>>) {
  const reported = (await work('Waiting for review', 'Order.')).result.object as string;
  const take = await f.apply('fixture-codex', { operation: 'take', task: reported, expected: (await f.thread(reported)).basis.task!.expected });
  await f.apply('fixture-codex', { operation: 'report', task: reported, expected: (await f.thread(reported)).basis.task!.expected, sortie: take.result.key, summary: 'Ready.', evidence: [{ reference: 'browser fixture', observation: 'Delivered.' }] });
}
