import { test, expect } from '@playwright/test';
import { writeFileSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';
import type { Journal } from '../src/journal.ts';

const ac = resolve('../target/debug/ac');
const hostile = '<script>alert("source")</script> & preserve whitespace';

function fixture() {
  const directory = mkdtempSync(join(tmpdir(), 'ac-journal-view-'));
  const store = join(directory, 'store');
  const log = join(directory, 'source.jsonl');
  const records = [
    { type: 'session_meta', payload: { id: 'browser-session' } },
    { type: 'response_item', timestamp: '2026-12-05T00:00:00Z', payload: { type: 'message', id: 'proposal', role: 'assistant',
      content: [{ type: 'output_text', text: 'Proposed work: let the reader recover an original request.' }] } },
    { type: 'response_item', timestamp: '2026-12-05T00:01:00Z', payload: { type: 'message', id: 'request', role: 'user',
      content: [{ type: 'input_text', text: '  ' + hostile + '\nContinue.  ' }],
      internal_chat_message_metadata_passthrough: { content_item_metadata: [{ provenance: { type: 'user' } }] } } },
  ];
  writeFileSync(log, records.map(record => JSON.stringify(record) + '\n').join(''));
  const imported = JSON.parse(execFileSync(ac, ['conversations', 'import', 'codex', store, log], { encoding: 'utf8' }));
  let serial = 0;
  function apply(actor: string, command: Record<string, unknown>) {
    const key = 'operation-' + ++serial;
    const path = join(directory, key + '.json');
    writeFileSync(path, JSON.stringify({ key, actor, command }));
    execFileSync(ac, ['journal', 'apply', store, path]);
    return key;
  }
  const mission = apply('officer', { operation: 'mission', title: 'Shared intent', intent: 'Recover original requests and current acceptance.',
    source: { session: 'browser-session', event: 'request', snapshot: imported[0].snapshot } });
  const task = apply('officer', { operation: 'task', mission, mission_revision: 1, title: 'Read the journal',
    requirements: 'The original context and current assessment are visible.', consumer: 'reader', authority: 'Delegated browser qualification.', reference: null });
  const expected = { mission_revision: 1, revision: 1, generation: 0 };
  const sortie = apply('worker', { operation: 'claim', task, expected });
  expected.generation = 1;
  const report = apply('worker', { operation: 'report', task, expected, sortie, summary: 'Published the readable journal.',
    evidence: [{ reference: 'file:///tmp/observed.html', observation: hostile }] });
  apply('reader', { operation: 'assess', task, expected, report, verdict: 'accept', summary: 'I recovered the original request and context.',
    evidence: [{ reference: 'browser-observation', observation: 'Counterexample: Stale source.\nRuled out by reading the original source and exact revision.' }] });
  function render() {
    const json = execFileSync(ac, ['journal', 'show', store], { encoding: 'utf8' });
    const input = join(directory, 'projection.json');
    const output = join(directory, 'journal.html');
    writeFileSync(input, json);
    execFileSync(process.execPath, ['render.ts', 'journal', input, output]);
    return { data: JSON.parse(json) as Journal, url: pathToFileURL(output).href };
  }
  return { directory, task, expected, apply, render };
}

{
  const width = 390;
  test('journal projects a real committed workflow offline at phone and desktop widths', async ({ page, context }) => {
    const f = fixture();
    try {
      const failures: string[] = [];
      page.on('pageerror', error => failures.push(error.message));
      page.on('console', message => { if (message.type() === 'error') failures.push(message.text()); });
      await context.setOffline(true);
      await page.setViewportSize({ width, height: 1000 });
      const projection = f.render();
      await page.goto(projection.url);
      await expect(page.getByRole('heading', { level: 1 })).toContainText('Operations journal');
      const task = page.locator('#task-' + f.task);
      await expect(task.locator('.status')).toHaveText('accepted');
      await expect(task.locator('.assessment')).toContainText('Accepted by reader');
      await expect(task.locator('.report .evidence')).toContainText(hostile);
      await expect(page.locator('script')).toHaveCount(0);
      await page.getByText('Read cited sources and prior intent', { exact: true }).click();
      await expect(page.locator('.original:not(.request)')).toContainText('Proposed work:');
      expect(await page.locator('.request blockquote p').textContent()).toBe('  ' + hostile + '\nContinue.  ');
      await page.locator('.mission').getByText('Source identity and original record', { exact: true }).click();
      await expect(page.locator('.mission')).toContainText(projection.data.missions[0].revisions[0].source.snapshot);
      await task.locator('.history summary').click();
      await expect(task.locator('.history')).toContainText('Consumer assessments');
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      await page.setViewportSize({ width: 1440, height: 1000 });
      await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
      await expect(task.locator('.assessment')).toBeVisible();
      await page.setViewportSize({ width, height: 1000 });
      f.apply('officer', { operation: 'revise', task: f.task, expected: f.expected, title: 'New requirement', requirements: 'Also show waiting conditions.',
        consumer: 'reader', authority: 'Delegated browser qualification.', reason: 'The intent changed.' });
      await page.goto(f.render().url);
      await expect(task.locator('.status')).toHaveText('ready');
      await expect(task.locator('.assessment')).toHaveCount(0);
      await task.locator('.history summary').click();
      await expect(task.locator('.history')).toContainText('I recovered the original request and context.');
      const changed = { ...f.expected, revision: 2 };
      const newSortie = f.apply('worker', { operation: 'claim', task: f.task, expected: changed });
      changed.generation = 2;
      f.apply('worker', { operation: 'wait', task: f.task, expected: changed, sortie: newSortie,
        reason: 'Receipt unknown.', resume_when: 'The remote write is reconciled.', uncertain: true });
      await page.goto(f.render().url);
      await expect(task.locator('.status')).toHaveText('waiting');
      await expect(task.locator('.report')).toContainText('Uncertain outcome');
      await expect(task.locator('.report')).toContainText('The remote write is reconciled.');
      expect(failures).toEqual([]);
    } finally { rmSync(f.directory, { recursive: true, force: true }); }
  });
}
