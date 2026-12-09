import { readFile, writeFile, mkdir, mkdtemp, rm } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
import { compile } from 'svelte/compiler';
import { render } from 'svelte/server';

/** @param {string} name @param {Record<string, unknown>} props @param {string} output */
export async function renderPage(name, props, output) {
  const filename = `src/${name}.svelte`;
  const component = compile(await readFile(filename, 'utf8'), { filename, generate: 'server', css: 'external' });
  if (component.warnings.length) throw new Error(component.warnings.map(w => `${w.code}: ${w.message}`).join('\n'));
  await mkdir('build', { recursive: true });
  const directory = await mkdtemp(resolve('build/render-'));
  try {
    const built = `${directory}/${name}.mjs`;
    await writeFile(built, component.js.code);
    const { default: Page } = await import(pathToFileURL(resolve(built)).href);
    const { body, head } = render(Page, { props });
    const tokens = await readFile('src/tokens.css', 'utf8');
    await mkdir(resolve(output, '..'), { recursive: true });
    await writeFile(output, `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">${head}<style>${tokens}${component.css?.code ?? ''}</style></head><body>${body}</body></html>`);
    console.log(output);
  } finally { await rm(directory, { recursive: true, force: true }); }
}
