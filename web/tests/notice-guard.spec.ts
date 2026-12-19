import { test, expect } from '@playwright/test';
import { auditSource, auditWorkspace, validateCatalog, type NoticeEntry } from '../scripts/notice-guard.ts';

const valid = {
  role: 'alert',
  lifetime: { kind: 'first-of', triggers: [{ kind: 'time', ms: 7000 }, { kind: 'next-input' }] },
  where: 'test',
  disappears: 'First of 7 seconds or the next input',
} satisfies NoticeEntry;

test('a notice without a lifetime condition is rejected', () => {
  const missing = validateCatalog({ 'no-lifetime': { role: 'status', where: 'x', disappears: 'never' } });
  expect(missing.issues.map(issue => issue.message)).toContain('no-lifetime: lifetime is required; a notice without a lifetime is rejected');
  expect(validateCatalog({ 'zero-time': { ...valid, lifetime: { kind: 'time', ms: 0 } } }).issues.map(issue => issue.message)).toContain('zero-time: time lifetime needs a positive ms');
  expect(validateCatalog({ 'bad-kind': { ...valid, lifetime: { kind: 'forever' } } }).issues.map(issue => issue.message)).toContain('bad-kind: lifetime must be cause, next-input, time or first-of');
  expect(validateCatalog({ 'no-triggers': { ...valid, lifetime: { kind: 'first-of', triggers: [{ kind: 'time', ms: 10 }] } } }).issues.map(issue => issue.message)).toContain('no-triggers: first-of needs at least two triggers');
  expect(validateCatalog({ 'no-disappears': { ...valid, disappears: '  ' } }).issues.map(issue => issue.message)).toContain('no-disappears: disappears must state the lifetime condition');
  expect(validateCatalog({ 'no-where': { ...valid, where: '' } }).issues.map(issue => issue.message)).toContain('no-where: where must name the display site');
  expect(validateCatalog({ 'bad-role': { ...valid, role: 'dialog' } }).issues.map(issue => issue.message)).toContain('bad-role: role must be alert, status or none');
  expect(validateCatalog({ 'ok': valid }).entries).toHaveProperty('ok');
});

test('notice text, roles and unknown ids outside Notice are rejected', () => {
  const entries = { 'known': valid };
  const audit = (source: string) => auditSource(source, 'src/Test.svelte', entries).map(issue => issue.message);
  expect(audit('<p class="muted">Could not save</p>')).toEqual([expect.stringContaining('must render through <Notice>')]);
  expect(audit('<p>Save failed</p>')).toEqual([expect.stringContaining('must render through <Notice>')]);
  expect(audit('<p role="alert">Saved</p>')).toEqual([expect.stringContaining('raw role="alert" must be emitted by <Notice>')]);
  expect(audit('<div class="warning">Heads up</div>')).toEqual([expect.stringContaining('notice class "warning" must render through <Notice>')]);
  expect(audit('<Notice id="unknown">Nope</Notice>')).toEqual([expect.stringContaining('is not in src/notices.json')]);
  expect(audit('<Notice>Nope</Notice>')).toEqual([expect.stringContaining('<Notice> needs a static id')]);
  expect(audit('<span data-notice="missing">Nope</span>')).toEqual([expect.stringContaining('data-notice="missing" is not in src/notices.json')]);
  expect(audit('<Notice id="known">Saved</Notice>')).toEqual([]);
  expect(audit('<p data-label="status">Ready</p>')).toEqual([]);
});

test('the workspace catalog has no lifetime-less or unused notices', async () => {
  const { issues, entries, referenced } = await auditWorkspace();
  expect(issues).toEqual([]);
  expect(Object.keys(entries).length).toBeGreaterThan(50);
  expect(referenced.length).toBe(Object.keys(entries).length);
  for (const [id, entry] of Object.entries(entries)) {
    expect(entry.where.trim(), `${id} where`).not.toBe('');
    expect(entry.disappears.trim(), `${id} disappears`).not.toBe('');
    expect(['cause', 'next-input', 'time', 'first-of'], `${id} lifetime`).toContain(entry.lifetime.kind);
  }
});
