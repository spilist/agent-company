import { readFile } from 'node:fs/promises';
import { layout } from './src/layout.ts';
import { renderPage } from './render.mjs';

const input = process.argv[2] ?? 'build/company.json';
const output = process.argv[3] ?? 'dist/company.html';
/** @type {import('./src/layout.ts').Projection} */
const data = JSON.parse(await readFile(input, 'utf8'));
await renderPage('Company', { data, graphs: data.views.map(layout) }, output);
