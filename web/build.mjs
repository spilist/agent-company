import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
import { compile } from 'svelte/compiler';
import { render } from 'svelte/server';
import { layout } from './src/layout.ts';

const input = process.argv[2] ?? 'build/company.json';
const output = process.argv[3] ?? 'dist/company.html';
/** @type {import('./src/layout.ts').Projection} */
const data = JSON.parse(await readFile(input, 'utf8'));
const component = compile(await readFile('src/Company.svelte', 'utf8'), {
  filename: 'src/Company.svelte', generate: 'server', css: 'external',
});
if (component.warnings.length) throw new Error(component.warnings.map(w => `${w.code}: ${w.message}`).join('\n'));
await mkdir('build', { recursive: true });
await writeFile('build/Company.mjs', component.js.code);
const { default: Company } = await import(pathToFileURL(resolve('build/Company.mjs')).href);
const { body, head } = render(Company, { props: { data, graphs: data.views.map(layout) } });
await mkdir(resolve(output, '..'), { recursive: true });
await writeFile(output, `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">${head}<style>${component.css?.code ?? ''}</style></head><body>${body}</body></html>`);
console.log(output);
