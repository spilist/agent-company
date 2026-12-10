import { test, expect, type Page } from '@playwright/test';
import { Fixture } from './workspace-fixture.ts';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { lstat, mkdir, readdir, readFile, readlink, symlink, stat } from 'node:fs/promises';
import { join, resolve } from 'node:path';

const binary = resolve('../target/debug/ac');
const assets = resolve('dist/workspace');

/** Every file under root, by content hash; links by target, never followed. */
async function digest(root: string): Promise<string[]> {
  const found: [string, string][] = [];
  async function walk(dir: string) {
    for (const entry of (await readdir(dir)).sort()) {
      const path = join(dir, entry);
      const info = await lstat(path);
      if (info.isDirectory()) await walk(path);
      else if (info.isSymbolicLink()) found.push([path.slice(root.length), `-> ${await readlink(path)}`]);
      else if (info.isFile()) found.push([path.slice(root.length), createHash('sha256').update(await readFile(path)).digest('hex')]);
    }
  }
  await walk(root);
  return found.sort().map(([name, hash]) => `${name}:${hash}`);
}

/** Seeded history: a goal with two tasks and numbered conditions, plus the goal's conversation. */
async function company(f: Fixture, page: Page) {
  await f.connect(page);
  const thread = await f.say(page, 'Make first use work without my help.');
  await f.enroll();
  const source = f.show().comments[0].source;
  const goal = (await f.apply('fixture-codex', { operation: 'interpret', thread, basis: f.thread(thread).basis, mission: null, mission_revision: null, title: 'First use works', intent: 'Own installation failures.', source, reason: 'Interpret the original request.' })).result.object;
  const work = (title: string, requirements: string) => f.apply('fixture-codex', { operation: 'work', thread, basis: f.thread(thread).basis, mission: goal, mission_revision: 1, title, requirements, consumer: 'fixture-claude', session: null });
  await work('Observe the journey', '1. The failed caller is kept.\n2. The cause is named.');
  await work('Repair the cause', 'The repair is verified.');
  await page.getByRole('button', { name: 'Close conversation', exact: true }).click();
  await page.goto(`${f.origin}/agent-company/`);
}

test('look captures the installed build on a disposable copy and leaves the store untouched', async ({ page }) => {
  test.setTimeout(240000);
  const f = new Fixture();
  try {
    await f.start();
    await company(f, page);
    await f.stop();
    // Install the build the test just built, the way upgrade does: runtime/current/ac + workspace.
    const current = join(f.store, 'runtime', 'current');
    await mkdir(current, { recursive: true });
    await symlink(binary, join(current, 'ac'));
    await symlink(assets, join(current, 'workspace'));
    const out = join(f.directory, 'captured');
    const before = await digest(f.store);
    // The capture folds its perf.json into the trend history; keep a test
    // fold out of the committed history file.
    const history = join(f.directory, 'perf-history.json');
    const look = execFileSync(binary, ['workspace', 'look', f.store, out], { encoding: 'utf8', cwd: resolve('..'), env: { ...process.env, AC_REPOSITORIES: f.repositories(), AC_PERF_HISTORY: history } });
    expect(look).toContain('Captured into');
    expect(await digest(f.store)).toEqual(before);
    const files = await readdir(out);
    const photos = files.filter(name => name.endsWith('.png')).sort();
    expect(photos).toEqual(['files-1280x800.png', 'files-390x844-touch.png', 'goal-board-1280x800.png', 'goal-board-390x844-touch.png', 'level0-1280x800.png', 'level0-390x844-touch.png', 'links-1280x800.png', 'links-390x844-touch.png', 'postit-1280x800.png', 'postit-390x844-touch.png', 'repository-1280x800.png', 'repository-390x844-touch.png']);
    for (const name of photos) expect((await stat(join(out, name))).size, name).toBeGreaterThan(1000);
    const rules = JSON.parse(await readFile(join(out, 'rules.json'), 'utf8')) as { screens: { screen: string; size: string; rules: { rule: string; pass: boolean; actual: string }[] }[] };
    expect(rules.screens).toHaveLength(12);
    for (const screen of rules.screens) {
      const image = await readFile(join(out, `${screen.screen}-${screen.size}.png`));
      expect(image.subarray(1, 4).toString(), `${screen.screen} is a PNG`).toBe('PNG');
      for (const rule of screen.rules) expect(rule.pass, `${screen.screen} ${screen.size} ${rule.rule}: ${rule.actual}`).toBe(true);
    }
    expect(await readFile(join(out, 'rules.md'), 'utf8')).toContain('- pass squares-only');
    const perf = JSON.parse(await readFile(join(out, 'perf.json'), 'utf8')) as { boardOpenMs: number; keyVisibleMs: number; commentMs: number; commentFound: boolean };
    expect(perf.boardOpenMs).toBeGreaterThan(0);
    expect(perf.keyVisibleMs).toBeGreaterThan(0);
    expect(perf.commentMs).toBeGreaterThan(0);
    expect(perf.commentFound).toBe(true);
  } finally {
    await f.close();
  }
});
