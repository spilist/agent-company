import { readFile, writeFile, mkdir, mkdtemp, rm } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
import { globSync, readFileSync } from 'node:fs';
import { layout, type Projection } from './src/layout.ts';
import type { Journal } from './src/journal.ts';
import { parse, compile } from 'svelte/compiler';
import { render } from 'svelte/server';

const [, , mode, input = `build/${mode}.json`, output = `dist/${mode}.html`] = process.argv;
if (mode === 'styles') styles();
else if (mode === 'company') {
  const data: Projection = JSON.parse(await readFile(input, 'utf8'));
  await renderPage('Company', { data, graphs: data.views.map(layout) });
} else if (mode === 'journal') {
  const data: Journal = JSON.parse(await readFile(input, 'utf8'));
  if (data.schema !== 'ac.journal.v1') throw new Error('Unsupported journal projection; regenerate with ac journal show.');
  await renderPage('Journal', { data });
} else throw new Error('Expected company, journal or styles.');

async function renderPage(name: string, props: Record<string, unknown>) {
  const filename = `src/${name}.svelte`;
  const component = compile(await readFile(filename, 'utf8'), { filename, generate: 'server', css: 'external' });
  if (component.warnings.length) throw new Error(component.warnings.map(w => `${w.code}: ${w.message}`).join('\n'));
  await mkdir('build', { recursive: true });
  const directory = await mkdtemp(resolve('build/render-'));
  try {
    const built = `${directory}/${name}.js`;
    await writeFile(built, component.js.code);
    const { default: Page } = await import(pathToFileURL(resolve(built)).href);
    const { body, head } = render(Page, { props });
    const tokens = await readFile('src/tokens.css', 'utf8');
    await mkdir(resolve(output, '..'), { recursive: true });
    await writeFile(output, `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">${head}<style>${tokens}${component.css?.code ?? ''}</style></head><body>${body}</body></html>`);
    console.log(output);
  } finally { await rm(directory, { recursive: true, force: true }); }
}

// Let Svelte locate declarations and dynamic styles. Rust checks their values.
function styles() {
  const rows: unknown[] = [];
  for (const file of globSync('src/**/*.{svelte,css}', { exclude: ['src/Journal.svelte', 'src/Company.svelte'] })) {
    const source = readFileSync(file, 'utf8');
    const css = file.endsWith('.css');
    const tree = parse(css ? `<style>${source}</style>` : source, { modern: true });
    function visit(value: unknown) {
      if (!value || typeof value !== 'object') return;
      const node = value as { type: string; name: string; property: string; value: string; start: number; end: number };
      const declaration = node.type === 'Declaration';
      if (declaration || node.type === 'StyleDirective' || (node.type === 'Attribute' && node.name.toLowerCase() === 'style')) {
        const offset = css ? '<style>'.length : 0;
        const start = node.start - offset;
        rows.push([file, source.slice(0, start).split('\n').length, source.slice(start, node.end - offset),
          declaration ? node.property : node.name, declaration ? node.value : null, node.type === 'Attribute']);
      }
      for (const child of Object.values(value)) visit(child);
    }
    visit(tree.css);
    visit(tree.fragment);
  }
  console.log(JSON.stringify(rows));
}
