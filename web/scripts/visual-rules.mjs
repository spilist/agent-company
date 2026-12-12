import { globSync, readFileSync } from 'node:fs';
import { parse } from 'svelte/compiler';

function visit(node, inspect) {
  if (!node || typeof node !== 'object') return;
  inspect(node);
  for (const child of Object.values(node)) visit(child, inspect);
}

const tokens = new Set();
const sheet = css => parse(`<style>${css}</style>`, { modern: true }).css;
visit(sheet(readFileSync('src/tokens.css', 'utf8')), node => {
  if (node.type === 'Declaration' && node.property.startsWith('--')) tokens.add(node.property);
});

const width = /^(?:min-|max-)?(?:width|inline-size)$/;
const paint = /^background(?:-|$)/;
const space = /^(?:(?:margin|padding)(?:-|$)|(?:(?:grid-)?(?:row-|column-)?)gap$)/;
const governed = name => width.test(name) || paint.test(name) || space.test(name) || tokens.has(name);
function shared(value, role) {
  const name = /^var\((--[\w-]+)\)$/.exec(value)?.[1];
  return tokens.has(name) && role.test(name);
}

function allowed(name, value) {
  if (tokens.has(name)) return false;
  if (width.test(name)) {
    return ['0', 'auto', '100%', '100vw', 'none', 'max-content'].includes(value) || shared(value, /^--(?:width-|tap$)/);
  }
  if (paint.test(name)) {
    return ['none', 'transparent'].includes(value) || shared(value, /^--(?:bg|row|surface|surface-hi|need-bg|fg|page|on|termbg)$/);
  }
  if (space.test(name)) {
    const parts = value.replace(/calc\(-1 \* (var\(--[\w-]+\))\)/g, '$1').split(/\s+/);
    return parts.every(part => ['0', 'auto'].includes(part) || shared(part, /^--(?:g\d+$|space-|sl$|sr$|width-rail$)/));
  }
  return true;
}

for (const file of globSync('src/**/*.{svelte,css}', {
  exclude: ['src/tokens.css', 'src/Journal.svelte', 'src/Company.svelte'],
})) {
  const source = readFileSync(file, 'utf8');
  const component = file.endsWith('.svelte');
  const tree = component ? parse(source, { modern: true }) : { css: sheet(source) };
  function reject(node) {
    const offset = component ? 0 : '<style>'.length;
    const line = source.slice(0, node.start - offset).split('\n').length;
    console.error(`${file}:${line} use shared rules from tokens.css for ${source.slice(node.start - offset, node.end - offset)}`);
    process.exitCode = 1;
  }
  visit(tree.css, node => {
    if (node.type === 'Declaration' && !allowed(node.property.toLowerCase(), node.value)) reject(node);
  });
  visit(tree.fragment, node => {
    if (node.type === 'StyleDirective' && governed(node.name.toLowerCase())) reject(node);
    if (node.type === 'Attribute' && node.name.toLowerCase() === 'style') reject(node);
  });
}
