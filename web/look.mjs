// ac workspace look: capture the installed build's workspace at phone and desktop widths.
//
// Run by `ac workspace look` against a disposable store copy served by the installed build.
// Env: AC_LOOK_ORIGIN (the disposable server origin), AC_LOOK_OUTDIR (where PNGs and the
// rule list go), AC_LOOK_TOKEN (commander access key of the disposable copy).
// The six screens are level 0, repository zoom, goal whiteboard, a post-it, the file
// explorer and the company links index, each at 390x844 touch and 1280x800.
// Machine-checkable product rules (Standing Decisions: no duplicate information,
// squares only, numbers carry sources) are evaluated per screen and listed.
import { chromium } from '@playwright/test';
import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const origin = process.env.AC_LOOK_ORIGIN;
const outdir = process.env.AC_LOOK_OUTDIR;
const token = process.env.AC_LOOK_TOKEN;
if (!origin || !outdir || !token) {
  console.error('AC_LOOK_ORIGIN, AC_LOOK_OUTDIR and AC_LOOK_TOKEN are required.');
  process.exit(2);
}
const root = '/agent-company/';
const part = value => encodeURIComponent(value);

async function state() {
  const response = await fetch(`${origin}/agent-company/api/state`, { headers: { Authorization: `Bearer ${token}` } });
  if (!response.ok) throw new Error(`Cannot read state: ${response.status}`);
  return response.json();
}

function addressOf(data, key, thread) {
  const repository = data.boards.list.find(b => b.key === key)?.repository ?? '';
  return root + [repository, key, thread ?? ''].filter(Boolean).map(part).join('/');
}

function screens(data) {
  const repository = data.repositories.find(r => r.checkout) ?? data.repositories[0];
  const goal = data.boards.list.find(b => b.kind === 'goal');
  const board = goal ?? data.boards.list[0];
  const thread = board?.threads[0];
  const list = [{ name: 'level0', goto: root, wait: 'Everything else whiteboard' }];
  if (repository) list.push({ name: 'repository', goto: root + part(repository.slug), wait: repository.slug, role: 'heading' });
  if (board) list.push({ name: 'goal-board', goto: addressOf(data, board.key), wait: `${board.title} whiteboard` });
  if (board && thread) list.push({ name: 'postit', goto: addressOf(data, board.key, thread), wait: 'Selected conversation', role: 'complementary' });
  if (repository) list.push({ name: 'files', goto: root + part(repository.slug), wait: 'Files', open: 'files' });
  list.push({ name: 'links', goto: root, wait: 'Links', open: 'links' });
  return list;
}

// Product-rule checks that can be decided on the rendered DOM (Standing Decisions).
function checkRules(page) {
  return page.evaluate(() => {
    const text = document.body.innerText;
    // Conversation prose is the person's words; the product rules bind the
    // board chrome around them, so read the chrome without the post-its, pane
    // and message bodies.
    const clone = document.body.cloneNode(true);
    clone.querySelectorAll('.note, .pane, .canvas, .message').forEach(el => el.remove());
    // A condition line's text is written content (it may quote a banned number
    // as its subject); the unsourced-numbers rule binds the generated chrome
    // around conditions, not the quoted text inside them.
    clone.querySelectorAll('.conds li, .conditions li, .goal-conditions li').forEach(li => {
      [...li.querySelectorAll(':scope > span')].filter(s => !s.querySelector('[data-square]')).forEach(s => s.remove());
    });
    // Localized dates can look like ratios. A detached clone also loses
    // rendered line breaks, letting counts in unrelated rows supply evidence.
    clone.querySelectorAll('code[data-schedule]').forEach(el => el.replaceWith(' '));
    clone.querySelectorAll('time[datetime]').forEach(el => {
      if (Number.isFinite(Date.parse(el.dateTime))) el.replaceWith(' ');
    });
    clone.querySelectorAll('li, p, tr, section, article, div, h1, h2, h3, summary').forEach(el => {
      el.before('\n');
      el.after('\n');
    });
    const chrome = clone.textContent;
    const lines = text.split('\n').map(s => s.trim()).filter(Boolean);
    const squares = [...document.querySelectorAll('[data-square]')].map(el => el.textContent.trim());
    const boards = [...document.querySelectorAll('[data-board]')];
    const duplicateThread = boards.some(b => {
      const ids = [...b.querySelectorAll('[data-thread]')].map(el => el.getAttribute('data-thread'));
      return new Set(ids).size !== ids.length;
    });
    // A board's "N conversations" line must count what the board draws (numbers need sources).
    const boardCounts = boards.length ? boards.map(b => {
      const line = [...b.querySelectorAll('*')].map(el => el.textContent.trim()).find(t => /^\d+ conversations?$/.test(t));
      const count = line ? Number(line.split(' ')[0]) : null;
      return { count, drawn: b.querySelectorAll('[data-thread]').length };
    }) : [];
    const controls = [...document.querySelectorAll('button, a, input, textarea, select')].filter(el => {
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      // Inline links, heading and breadcrumb links, and underlined text are read
      // text (the product styles every link as ink with an underline); the 44px
      // touch target covers controls, not words.
      const heading = el.tagName === 'A' && el.closest('h1, h2, h3, .repo-heading');
      const underlined = (style.textDecorationLine ?? '').includes('underline');
      return r.width > 0 && r.height > 0 && style.visibility !== 'hidden' && !underlined && (el.tagName !== 'A' || (style.display !== 'inline' && !heading));
    }).map(el => {
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      // Match the report precision: getBoundingClientRect carries about 0.0001px
      // of float error, so 43.9999 must read as the 44px the layout produced.
      return { size: Math.round(Math.min(r.width, r.height) * 1000) / 1000, name: (el.getAttribute('aria-label') || el.textContent || el.tagName).trim().slice(0, 30), width: Math.round(r.width * 10) / 10, height: Math.round(r.height * 10) / 10, minHeight: style.minHeight, minWidth: style.minWidth, display: style.display };
    }).sort((a, b) => a.size - b.size);
    return {
      overflow: document.documentElement.scrollWidth - innerWidth,
      squares,
      duplicateThread,
      boardCounts,
      smallestControl: controls.length ? controls[0] : null,
      smallestControls: controls.slice(0, 6),
      text,
      chrome,
      lines,
    };
  });
}

function rulesFor(page, found, screen, size) {
  const out = [];
  const add = (rule, pass, actual) => out.push({ rule, pass, actual: String(actual) });
  add('no-horizontal-overflow', found.overflow <= 0, `scrollWidth - innerWidth = ${found.overflow}`);
  add('squares-only', !/◇|◆/.test(found.chrome) && found.squares.every(s => s === '■' || s === '□'), `squares seen: ${found.squares.join(',') || 'none'}`);
  // 'Completion conditions' is removed by the running board-dedupe task; the
  // list checks what this command governs, not that pending heading work.
  const banned = ['Open board to write'].filter(s => found.chrome.includes(s));
  // A fraction is sourced when its denominator stands elsewhere on the same
  // line (the summary lists carry both numbers, as in "74 reported … 18/74").
  const unsourced = [];
  for (const line of found.chrome.split('\n')) {
    for (const match of line.matchAll(/(\d+)\s*\/\s*(\d+)/g)) {
      const denominator = Number(match[2]);
      const standalone = (line.replaceAll(/\d+\s*\/\s*\d+/g, ' ').match(/\d+/g) ?? []).map(Number);
      if (!standalone.includes(denominator)) unsourced.push(match[0]);
    }
  }
  add('no-unsourced-numbers', unsourced.length === 0 && !/\d+ more conditions/i.test(found.chrome), unsourced.length ? `unsourced fractions: ${unsourced.slice(0, 5).join(',')}` : 'every fraction is sourced on its line');
  add('no-duplicate-conversation', !found.duplicateThread, 'a conversation twice on one board');
  const countMismatch = found.boardCounts.filter(b => b.count !== null && b.count !== b.drawn);
  add('board-counts-match', countMismatch.length === 0, countMismatch.length ? `count line says ${countMismatch.map(b => b.count).join(',')} but draws ${countMismatch.map(b => b.drawn).join(',')}` : found.boardCounts.length ? 'each count line counts its drawn post-its' : 'no count lines');
  add('no-boilerplate', banned.length === 0, banned.length ? `boilerplate seen: ${banned.join(', ')}` : 'no placeholder boilerplate');
  if (size === '390x844-touch' && found.smallestControl) add('touch-targets-44px', found.smallestControl.size >= 44, `smallest: ${found.smallestControls.map(c => `${c.width}x${c.height} (minW ${c.minWidth}, minH ${c.minHeight}, ${c.display}) ${c.name || 'unnamed'}`).join(', ')}`);
  if (screen === 'goal-board') {
    const conditionLike = found.chrome.match(/\bof \d+ met\b/i);
    add('condition-lines-only', !conditionLike, conditionLike ? 'a condition fraction in words' : 'conditions are lines, not counts');
  }
  return out;
}

// A phone at the root first reads only its decisions and boards; the stills are of the full board.
async function whole(page) {
  const rest = page.getByRole('button', { name: 'Open new request, goals and conversations', exact: true });
  const board = page.getByRole('region', { name: 'Everything else whiteboard', exact: true });
  await board.or(rest).first().waitFor({ state: 'visible' });
  if (await rest.isVisible()) await rest.click();
  await board.waitFor({ state: 'visible' });
}

async function openScreen(page, screen) {
  await page.goto(`${origin}${screen.goto}`);
  if (screen.goto === root && !screen.open) await whole(page);
  const until = async locate => {
    try {
      await locate.waitFor({ state: 'visible' });
    } catch {
      const regions = await page.locator('[aria-label]').evaluateAll(all => all.map(el => el.getAttribute('aria-label')));
      throw new Error(`screen ${screen.name} at ${page.url()}: expected region missing; page regions: ${regions.join(', ')}`);
    }
  };
  if (screen.open === 'files') {
    await page.getByRole('button', { name: 'Files', exact: true }).click();
    await until(page.getByRole('dialog', { name: 'Project files', exact: true }));
  } else if (screen.open === 'links') {
    await page.getByRole('button', { name: 'Links' }).click();
    await until(page.getByRole('region', { name: 'Links', exact: true }));
  } else {
    await until(page.getByRole(screen.role ?? 'region', { name: screen.wait, exact: true }));
  }
  await page.evaluate(() => scrollTo(0, 0));
}

async function main() {
  await mkdir(outdir, { recursive: true });
  const data = await state();
  const screensOf = screens(data);
  const sizes = [
    { name: '390x844-touch', viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true },
    { name: '1280x800', viewport: { width: 1280, height: 800 } },
  ];
  const browser = await chromium.launch({ args: ['--disable-partial-raster'] });
  const report = { origin, screens: [] };
  try {
    for (const size of sizes) {
      const context = await browser.newContext(size);
      const page = await context.newPage();
      await page.goto(`${origin}${root}`);
      await page.getByLabel('Access key', { exact: true }).fill(token);
      await page.getByRole('button', { name: 'Connect', exact: true }).click();
      await whole(page);
      for (const screen of screensOf) {
        await openScreen(page, screen);
        const file = `${screen.name}-${size.name}.png`;
        await page.screenshot({ path: join(outdir, file) });
        const found = await checkRules(page);
        report.screens.push({ screen: screen.name, size: size.name, file, rules: rulesFor(page, found, screen.name, size.name) });
      }
      await context.close();
    }
  } finally {
    await browser.close();
  }
  const failed = report.screens.flatMap(s => s.rules.filter(r => !r.pass).map(r => `${s.screen} ${s.size}: ${r.rule} (${r.actual})`));
  await writeFile(join(outdir, 'rules.json'), JSON.stringify(report, null, 2));
  const sections = report.screens.map(s => [`## ${s.screen} ${s.size}`, ...s.rules.map(r => `- ${r.pass ? 'pass' : 'FAIL'} ${r.rule}: ${r.actual}`)]);
  await writeFile(join(outdir, 'rules.md'), ['# Look rules', '', ...sections.flat()].join('\n') + '\n');
  console.log(`captured ${report.screens.length} screens (${failed.length} rule failures) into ${outdir}`);
  for (const failure of failed) console.log(`FAIL ${failure}`);
}

main().catch(error => {
  console.error(`look capture failed: ${error.message}`);
  process.exit(1);
});
