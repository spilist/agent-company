import { test, expect } from '@playwright/test';
import { readFile, writeFile, mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { resolve, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';
import type { Projection } from '../src/layout.ts';

const url = pathToFileURL(resolve('dist/company.html')).href;
const original: Projection = JSON.parse(await readFile('build/company.json', 'utf8'));

{
  const width = 390;
  test('offline structure is navigable at phone and desktop widths', async ({ page, context }) => {
    const failures: string[] = [];
    page.on('pageerror', error => failures.push(error.message));
    page.on('console', message => { if (message.type() === 'error') failures.push(message.text()); });
    await context.setOffline(true);
    await page.setViewportSize({ width, height: 1000 });
    await page.goto(url);
    await expect(page.getByRole('heading', { level: 1 })).toContainText(original.catalogue.title);
    expect(await page.locator('script').count()).toBe(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    for (const view of original.views) {
      const section = page.locator('#' + view.id);
      await expect(section.locator('.node')).toHaveCount(view.nodes.length);
      await expect(section.locator('.edge')).toHaveCount(view.edges.length);
      await section.locator('.relationships summary').click();
      await expect(section.locator('.relationships li')).toHaveCount(view.edges.length);
    }
    // Every graph link resolves to one definition; text remains inside its node.
    expect(await page.locator('.diagram a').evaluateAll(links => links.every(link => {
      const target = link.getAttribute('href');
      return target && document.querySelectorAll(target).length === 1;
    }))).toBe(true);
    expect(await page.locator('.node').evaluateAll(nodes => nodes.every(node => {
      const rect = node.querySelector('rect')!;
      return Array.from(node.querySelectorAll('text')).every(text => {
        const box = text.getBBox();
        return box.x >= 0 && box.x + box.width <= Number(rect.getAttribute('width')) - 8;
      });
    }))).toBe(true);
    const link = page.locator('#command .diagram a').first();
    await link.focus();
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(new RegExp('#term-' + original.views[0].nodes[0].id + '$'));
    await page.setViewportSize({ width: 1440, height: 1000 });
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await expect(page.getByRole('heading', { level: 1 })).toContainText(original.catalogue.title);
    expect(failures).toEqual([]);
  });
}

test('changed canonical source reaches HTML exactly and is escaped', async ({ page }) => {
  const directory = await mkdtemp(join(tmpdir(), 'ac-company-view-'));
  try {
    const catalogue = structuredClone(original.catalogue);
    const label = '<img src=x onerror=alert(1)> & "changed"';
    catalogue.concepts.main.label = label;
    catalogue.relations.push({ source: 'commander', target: 'main', label: 'new source relation' });
    const source = join(directory, 'Company Source.yaml');
    const projection = join(directory, 'projection.json');
    const output = join(directory, 'company.html');
    await writeFile(source, JSON.stringify(catalogue));
    const json = execFileSync(resolve('../target/debug/ac'), ['company', 'describe', '--json', source], { encoding: 'utf8' });
    await writeFile(projection, json);
    execFileSync(process.execPath, ['render.ts', 'company', projection, output]);
    await page.goto(pathToFileURL(output).href);
    await expect(page.locator('#term-main h3')).toHaveText(label);
    await expect(page.locator('#command .node .label').filter({ hasText: label })).toHaveCount(1);
    await expect(page.locator('#command .edge text').filter({ hasText: 'new source relation' })).toHaveCount(1);
    await expect(page.locator('img')).toHaveCount(0);
    const data: Projection = JSON.parse(json);
    await page.locator('footer summary').click();
    await expect(page.locator('footer code')).toHaveText(data.sha256);
    catalogue.views[0].members.push('unknown');
    await writeFile(source, JSON.stringify(catalogue));
    expect(() => execFileSync(resolve('../target/debug/ac'), ['company', 'describe', '--json', source], { stdio: 'pipe' })).toThrow();
  } finally { await rm(directory, { recursive: true, force: true }); }
});
