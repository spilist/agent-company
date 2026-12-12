import { execFileSync } from 'node:child_process';
import { sveltekit } from '@sveltejs/kit/vite';
import adapter from '@sveltejs/adapter-static';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [sveltekit({
    version: { name: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim() },
    adapter: adapter({ pages: 'dist/workspace', assets: 'dist/workspace' }),
    paths: { base: '/agent-company', relative: false },
    csp: { mode: 'hash', directives: { 'script-src': ['self'] } },
  })],
});
