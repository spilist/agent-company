import { test, expect } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync as write } from 'node:fs';
import { join, resolve } from 'node:path';
import { Fixture } from './workspace-fixture.ts';

test('commander can inspect archived main terminal statements without asserting a work association', async ({ page, request }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    await f.start(); await f.connect(page);
    await f.say(page, 'Fixture authority source');
    const session = '00000000-0000-4000-8000-000000000001';
    await f.apply('commander', { operation: 'register', session: 'terminal-main', engine: 'claude', provider_session: session, label: 'Terminal main' });
    await f.apply('commander', { operation: 'register', session: 'terminal-next', engine: 'claude', provider_session: '00000000-0000-4000-8000-000000000004', label: 'Next main' });
    execFileSync(resolve('../target/debug/ac'), ['workspace', 'key', f.store, 'terminal-main']);
    execFileSync(resolve('../target/debug/ac'), ['workspace', 'key', f.store, 'terminal-next']);
    await f.apply('commander', { operation: 'commission', role: 'main', sessions: ['terminal-main','terminal-next'], scope: { kind: 'company' }, capabilities: ['create', 'work', 'manage', 'assess', 'publish'], source: f.show().comments[0].source, reason: 'Fixture only' });
    await f.apply('terminal-main', { operation: 'bind', commission: f.show().commissions[0].id, generation: 0, session: 'terminal-main', reason: 'Fixture only', evidence: [{ reference: 'fixture', observation: 'Bound test session' }] });
    const path = join(f.directory, 'terminal.jsonl');
    const row = { parentUuid: null, isSidechain: false, promptId: 'prompt', type: 'user', message: { role: 'user', content: '상황판 아이콘이 토글되는 것처럼 unique terminal request' }, permissionMode: 'bypassPermissions', origin: { kind: 'human' }, promptSource: 'typed', turnOrigin: 'human', uuid: 'terminal-event', timestamp: '2026-12-08T00:00:01.000Z', userType: 'external', entrypoint: 'cli', cwd: '/work/project', sessionId: session, version: '2.1.337' };
    const unknown = { ...row, uuid: 'uncertain-event', origin: { kind: 'unknown' }, promptSource: 'system', turnOrigin: 'unknown', message: { role: 'user', content: 'uncertain terminal text' } };
    const archived = Array.from({ length: 55 }, (_, index) => ({ ...row, uuid: `archive-page-${index}`, message: { role: 'user', content: `archive-page ${index}` } }));
    write(path, [row, unknown, ...archived].map(event => JSON.stringify(event)).join('\n') + '\n');
    execFileSync(resolve('../target/debug/ac'), ['conversations', 'import', 'claude', f.store, path]);
    const api = `${f.origin}/agent-company/api/terminal-search?q=unique`;
    expect((await request.get(api)).status()).toBe(401);
    const worker = readFileSync(join(f.store, 'credentials', 'fixture-codex.key'), 'utf8').trim();
    expect((await request.get(api, { headers: { Authorization: `Bearer ${worker}` } })).ok()).toBe(false);
    const result = await (await request.get(api, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    expect(result.matches[0].text).toContain('unique terminal request');
    expect(result.matches[0].source.event).toBe('terminal-event');
    const uncertain = await (await request.get(`${f.origin}/agent-company/api/terminal-search?q=uncertain`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    expect(uncertain.matches).toEqual([]);
    const archivePage = await (await request.get(`${f.origin}/agent-company/api/terminal-search?q=archive-page`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    expect(archivePage.matches).toHaveLength(50);
    const archiveRest = await (await request.get(`${f.origin}/agent-company/api/terminal-search?q=archive-page&offset=${archivePage.next_offset}&binding=${archivePage.binding}&session=${session}`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    expect(archiveRest.matches).toHaveLength(5);
    await page.getByRole('button', { name: 'Close conversation' }).click();
    await page.getByRole('button', { name: 'Boards and decisions' }).click();
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('unique terminal request');
    const terminal = page.getByRole('region', { name: 'Terminal archive observations' });
    await expect(terminal).toContainText('work association, selected branch and time within the main appointment are unknown');
    await terminal.locator('summary').click();
    await expect(terminal).toContainText('상황판 아이콘이 토글되는 것처럼 unique terminal request');
    const commission = f.show().commissions[0];
    await f.apply('terminal-next', { operation: 'bind', commission: commission.id, generation: commission.generation, session: 'terminal-next', reason: 'Test succession', evidence: [{ reference: 'fixture', observation: 'Changed main' }] });
    let prior = await (await request.get(api, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    for (let pageIndex = 0; pageIndex < 5 && !prior.matches.length && prior.next_binding_before; pageIndex++) {
      prior = await (await request.get(`${api}&binding_before=${prior.next_binding_before}`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    }
    expect(prior.matches[0].source.event).toBe('terminal-event');
  } finally { await f.close(); }
});


test('searches and interprets automatically captured inputs without asserting provenance', async ({ page, request }) => {
  const f = new Fixture();
  try {
    await page.setViewportSize({ width: 390, height: 844 });
    f.isolatedState = true; await f.start(); await f.connect(page); const thread = await f.say(page, 'Fixture authority source');
    const session = '00000000-0000-4000-8000-000000000002';
    await f.apply('commander', { operation: 'register', session: 'capture-main', engine: 'claude', provider_session: session, label: 'Capture main' });
    await f.apply('commander', { operation: 'register', session: 'alternate-main', engine: 'claude', provider_session: '00000000-0000-4000-8000-000000000003', label: 'Alternate main' });
    execFileSync(resolve('../target/debug/ac'), ['workspace', 'key', f.store, 'capture-main']);
    execFileSync(resolve('../target/debug/ac'), ['workspace', 'key', f.store, 'alternate-main']);
    await f.apply('commander', { operation: 'commission', role: 'main', sessions: ['capture-main','alternate-main'], scope: { kind: 'company' }, capabilities: ['create', 'work', 'manage', 'assess', 'publish'], source: f.show().comments[0].source, reason: 'Fixture only' });
    await f.apply('capture-main', { operation: 'bind', commission: f.show().commissions[0].id, generation: 0, session: 'capture-main', reason: 'Fixture only', evidence: [{ reference: 'fixture', observation: 'Bound test session' }] });
    await f.apply('fixture-codex', { operation: 'comment', thread, body: 'Recorded answer for the captured input' });
    const input = JSON.stringify({ hook_event_name: 'UserPromptSubmit', session_id: session, prompt: 'captured unique 입력 원문' });
    execFileSync(resolve('../target/debug/ac'), ['conversations', 'context-hook', 'claude'], { input, env: { ...process.env, XDG_STATE_HOME: f.stateHome } });
    const oldUnpartitioned = JSON.stringify({ hook_event_name: 'UserPromptSubmit', session_id: session, prompt: 'earlier unpartitioned request' });
    execFileSync(resolve('../target/debug/ac'), ['conversations', 'context-hook', 'claude'], { input: oldUnpartitioned, env: { ...process.env, XDG_STATE_HOME: f.stateHome } });
    await page.getByRole('button', { name: 'Close conversation' }).click();
    await page.getByRole('button', { name: 'Boards and decisions' }).click();
    const captured = page.getByRole('region', { name: 'Captured terminal inputs' });
    await expect(captured).toContainText('captured unique', { timeout: 20000 });
    await expect(captured).toContainText('Sender, selected branch, and work association are unknown');
    await captured.locator('summary').filter({ hasText: 'captured unique' }).click();
    await expect(captured).toContainText('captured unique 입력 원문');
    const response = await (await request.get(`${f.origin}/agent-company/api/terminal-inputs?q=captured%20unique`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    const source = response.matches[0];
    await expect(f.apply('fixture-codex', { operation: 'terminal_partition', session, input: source.id, digest: source.digest, previous: null, spans: [{ start: 0, end: Buffer.byteLength(source.text), kind: 'unknown', reference: null, reason: null }] })).rejects.toThrow();
    await captured.getByRole('button', { name: 'Interpret captured input' }).click();
    const editor = captured.getByRole('form', { name: 'Interpret captured input' });
    await editor.getByRole('textbox', { name: 'Input text' }).evaluate((e: HTMLTextAreaElement) => { e.focus(); e.setSelectionRange(9, 9); e.dispatchEvent(new Event('select', { bubbles: true })); });
    await editor.getByRole('button', { name: 'Split at cursor' }).click();
    await editor.getByLabel('Outcome').nth(1).selectOption('answered');
    await editor.getByLabel('Destination').selectOption({ label: 'Recorded answer for the captured input' });
    await editor.getByRole('button', { name: 'Save interpretation' }).click();
    await expect(captured).toContainText('Proposed interpretation');
    await expect(captured).toContainText('Recorded answer for the captured input');
    await expect(captured).toContainText('work association are unknown');
    await captured.getByRole('button', { name: 'Edit interpretation' }).click();
    await expect(editor.getByText('Part 2')).toBeVisible();
    await editor.getByRole('button', { name: 'Save interpretation' }).click();
    await expect(captured).toContainText('Proposed interpretation');
    const historyUrl = `${f.origin}/agent-company/api/terminal-partitions`;
    const worker = readFileSync(join(f.store, 'credentials', 'fixture-codex.key'), 'utf8').trim();
    expect((await request.get(historyUrl, { headers: { Authorization: `Bearer ${worker}` } })).ok()).toBe(false);
    const commission = f.show().commissions[0];
    await f.apply('alternate-main', { operation: 'bind', commission: commission.id, generation: commission.generation, session: 'alternate-main', reason: 'Test succession', evidence: [{ reference: 'fixture', observation: 'Changed main' }] });
    const afterSwitch = await (await request.get(`${f.origin}/agent-company/api/terminal-inputs?q=earlier%20unpartitioned`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    expect(afterSwitch.matches).toEqual([]);
    let prior = afterSwitch;
    for (let pageIndex = 0; pageIndex < 5 && !prior.matches.length && prior.next_binding_before; pageIndex++) {
      prior = await (await request.get(`${f.origin}/agent-company/api/terminal-inputs?q=earlier%20unpartitioned&binding_before=${prior.next_binding_before}`, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    }
    expect(prior.matches[0].text).toBe('earlier unpartitioned request');
    expect(prior.state).toBe('unverified');
    await page.getByRole('textbox', { name: 'Find a conversation' }).fill('earlier unpartitioned');
    for (let pageIndex = 0; pageIndex < 5 && !(await captured.getByText('earlier unpartitioned request').count()); pageIndex++) await captured.getByRole('button', { name: 'Search earlier inputs' }).click();
    await expect(captured).toContainText('earlier unpartitioned request');
    await captured.locator('summary').filter({ hasText: 'earlier unpartitioned' }).click();
    await captured.getByRole('button', { name: 'Interpret captured input' }).click();
    await captured.getByRole('form', { name: 'Interpret captured input' }).getByRole('button', { name: 'Save interpretation' }).click();
    await expect(captured).toContainText('Proposed interpretation');
    execFileSync('sqlite3', [join(f.stateHome!, 'agent-company', 'codex-inputs.sqlite3'), 'DELETE FROM input_event;']);
    const retained = await (await request.get(historyUrl, { headers: { Authorization: `Bearer ${f.token}` } })).json();
    expect(retained.matches.some((item: { source_text: string; spans: { kind: string }[] }) => item.source_text === 'captured unique 입력 원문' && item.spans[1].kind === 'answered')).toBe(true);
    const history = page.getByRole('region', { name: 'Retained terminal interpretations' });
    await expect(history).toContainText('current source availability are unknown');
    await history.locator('summary').filter({ hasText: 'captured unique' }).first().click();
    await expect(history).toContainText('captured unique 입력 원문');
    await expect(history).toContainText('destination');
  } finally { await f.close(); }
});
