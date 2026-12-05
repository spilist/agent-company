import { readFile } from 'node:fs/promises';
import { renderPage } from './render.mjs';

const input = process.argv[2] ?? 'build/journal.json';
const output = process.argv[3] ?? 'dist/journal.html';
/** @type {import('./src/journal.ts').Journal} */
const data = JSON.parse(await readFile(input, 'utf8'));
if (data.schema !== 'ac.journal.v1') throw new Error('Unsupported journal projection; regenerate with ac journal show.');
await renderPage('Journal', { data }, output);
