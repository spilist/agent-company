import { globSync, readFileSync } from 'node:fs';
import { parse } from 'svelte/compiler';

if (process.argv[2] !== 'styles') throw new Error('Expected styles.');
styles();

// Let Svelte locate declarations and dynamic styles. Rust checks their values.
function styles() {
  const rows: unknown[] = [];
  for (const file of globSync('src/**/*.{svelte,css}')) {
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
