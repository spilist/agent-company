import { execFileSync } from 'node:child_process';
import { sveltekit } from '@sveltejs/kit/vite';
import adapter from '@sveltejs/adapter-static';
import { defineConfig } from 'vite';

export default defineConfig({
  // AgentIcon masks must load from the workspace origin under the server's image policy.
  build: { assetsInlineLimit: file => file.endsWith('.svg') ? false : undefined },
  plugins: [sveltekit({
    version: { name: execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim() },
    adapter: adapter({ pages: 'dist/workspace', assets: 'dist/workspace' }),
    paths: { base: '/agent-company', relative: false },
    csp: { mode: 'hash', directives: { 'script-src': ['self'] } },
  })],
});
