#!/usr/bin/env node
import { readFile, readdir } from 'node:fs/promises';
import { join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parse } from 'svelte/compiler';

export type NoticeRole = 'alert' | 'status' | 'none';
export type NoticeTrigger = { kind: 'time'; ms: number } | { kind: 'next-input' };
export type NoticeLifetime =
  | { kind: 'cause' }
  | { kind: 'next-input' }
  | { kind: 'time'; ms: number }
  | { kind: 'first-of'; triggers: NoticeTrigger[] };

export type NoticeEntry = {
  role: NoticeRole;
  lifetime: NoticeLifetime;
  where: string;
  disappears: string;
};

export type AuditIssue = { file: string; line: number; message: string };

const NOTICE_COMPONENT = 'src/Notice.svelte';
const EXEMPT = new Map<string, string>([
  ['src/routes/design/+page.svelte', 'static design catalogue, never rendered to the commander'],
]);
const FORBIDDEN_CLASSES = new Set([
  'problem',
  'failure',
  'failed',
  'warning',
  'stale',
  'unkept',
  'alert',
  'error',
  'banner',
  'undo',
]);
const ERROR_STRONG = /\b(failed|unavailable|not found|not kept|not saved|not open|refused|disconnected|no confirmed receipt|no active receiver|nothing was pasted|clipboard access|did not|could not|couldn't|not answering|not accepted|limit reached|is missing|missing from|unreachable|error)\b/i;
const ERROR_START = /^(could not|cannot|can't|couldn't|failure|problem|error|unavailable|failed|missing|refused|not found)/i;
const ERROR_IDENTIFIER = /(error|problem|failure|failed|warning|unavailable)/i;

function errorText(text: string): boolean {
  const value = text.trim();
  return value !== '' && (ERROR_START.test(value) || ERROR_STRONG.test(value));
}

function lineAt(source: string, offset: number | undefined): number {
  if (offset === undefined) return 1;
  return source.slice(0, offset).split('\n').length;
}

function blank(value: unknown): boolean {
  return typeof value !== 'string' || value.trim() === '';
}

export function validateCatalog(raw: unknown, file = 'src/notices.json'): { entries: Record<string, NoticeEntry>; issues: AuditIssue[] } {
  const issues: AuditIssue[] = [];
  const entries: Record<string, NoticeEntry> = {};
  const add = (message: string) => issues.push({ file, line: 1, message });
  if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
    add('catalog must be an object keyed by notice id');
    return { entries, issues };
  }
  for (const [id, value] of Object.entries(raw as Record<string, unknown>)) {
    if (!/^[a-z][a-z0-9-]*$/.test(id)) add(`${id}: id must be lowercase ascii with hyphens`);
    if (typeof value !== 'object' || value === null || Array.isArray(value)) {
      add(`${id}: entry must be an object`);
      continue;
    }
    const entry = value as Record<string, unknown>;
    if (entry.role !== 'alert' && entry.role !== 'status' && entry.role !== 'none') add(`${id}: role must be alert, status or none`);
    if (blank(entry.where)) add(`${id}: where must name the display site`);
    if (blank(entry.disappears)) add(`${id}: disappears must state the lifetime condition`);
    const lifetime = entry.lifetime;
    if (typeof lifetime !== 'object' || lifetime === null || Array.isArray(lifetime)) {
      add(`${id}: lifetime is required; a notice without a lifetime is rejected`);
      continue;
    }
    const shape = lifetime as Record<string, unknown>;
    if (shape.kind === 'time') {
      if (typeof shape.ms !== 'number' || !Number.isFinite(shape.ms) || shape.ms <= 0) add(`${id}: time lifetime needs a positive ms`);
    } else if (shape.kind === 'next-input' || shape.kind === 'cause') {
      // These lifetimes need no parameter; the condition text above names the cause or input.
    } else if (shape.kind === 'first-of') {
      const triggers = shape.triggers;
      if (!Array.isArray(triggers) || triggers.length < 2) {
        add(`${id}: first-of needs at least two triggers`);
      } else {
        const kinds = new Set<string>();
        for (const trigger of triggers) {
          if (typeof trigger !== 'object' || trigger === null || Array.isArray(trigger)) {
            add(`${id}: first-of trigger must be an object`);
            continue;
          }
          const item = trigger as Record<string, unknown>;
          if (item.kind !== 'time' && item.kind !== 'next-input') add(`${id}: unknown first-of trigger ${String(item.kind)}`);
          if (kinds.has(String(item.kind))) add(`${id}: duplicate first-of trigger ${String(item.kind)}`);
          kinds.add(String(item.kind));
          if (item.kind === 'time' && (typeof item.ms !== 'number' || !Number.isFinite(item.ms) || item.ms <= 0)) add(`${id}: time trigger needs a positive ms`);
        }
      }
    } else {
      add(`${id}: lifetime must be cause, next-input, time or first-of`);
    }
    if (issues.length === 0 || issues.every(issue => !issue.message.startsWith(`${id}:`))) {
      entries[id] = value as NoticeEntry;
    }
  }
  return { entries, issues };
}

function expressionError(expression: unknown): string | undefined {
  if (typeof expression !== 'object' || expression === null) return undefined;
  const node = expression as { type?: string; name?: string; value?: unknown; raw?: string; quasis?: unknown[]; expressions?: unknown[]; [key: string]: unknown };
  if (node.type === 'Identifier' && typeof node.name === 'string' && ERROR_IDENTIFIER.test(node.name)) return node.name;
  if (node.type === 'Literal' && typeof node.value === 'string') {
    const word = node.value.trim().toLowerCase();
    if (word !== 'available' && word !== 'unavailable' && errorText(node.value)) return node.value;
  }
  if (node.type === 'TemplateElement' && typeof node.value === 'object' && node.value !== null && errorText(String((node.value as { raw?: string }).raw ?? ''))) return 'template text';
  if (Array.isArray(node.quasis)) {
    for (const quasi of node.quasis) {
      const hit = expressionError(quasi);
      if (hit) return hit;
    }
  }
  if (Array.isArray(node.expressions)) {
    for (const part of node.expressions) {
      const hit = expressionError(part);
      if (hit) return hit;
    }
  }
  for (const [key, child] of Object.entries(node)) {
    if (['loc', 'start', 'end', 'type', 'name', 'value', 'raw', 'quasis', 'expressions'].includes(key)) continue;
    if (typeof child === 'object' && child !== null) {
      if (Array.isArray(child)) {
        for (const part of child) {
          const hit = expressionError(part);
          if (hit) return hit;
        }
      } else {
        const hit = expressionError(child);
        if (hit) return hit;
      }
    }
  }
  return undefined;
}

function attribute(node: { attributes?: unknown[] }, name: string): Record<string, unknown> | undefined {
  for (const item of node.attributes ?? []) {
    if (typeof item === 'object' && item !== null && (item as { type?: string }).type === 'Attribute' && (item as { name?: string }).name === name) return item as Record<string, unknown>;
  }
  return undefined;
}

function staticValue(value: unknown): string | undefined {
  if (!Array.isArray(value)) return undefined;
  let text = '';
  for (const part of value) {
    if (typeof part !== 'object' || part === null || (part as { type?: string }).type !== 'Text') return undefined;
    text += String((part as { data?: string }).data ?? '');
  }
  return text;
}

export function auditSource(source: string, file: string, entries: Record<string, NoticeEntry>, referenced?: Set<string>): AuditIssue[] {
  const issues: AuditIssue[] = [];
  const add = (offset: number | undefined, message: string) => issues.push({ file, line: lineAt(source, offset), message });
  let ast: { fragment?: unknown };
  try {
    ast = parse(source, { modern: true, filename: file }) as unknown as { fragment?: unknown };
  } catch (cause) {
    add(0, `cannot parse Svelte: ${cause instanceof Error ? cause.message : String(cause)}`);
    return issues;
  }

  const visitFragment = (fragment: unknown, insideNotice: boolean, neutral = false) => {
    if (typeof fragment !== 'object' || fragment === null) return;
    const nodes = (fragment as { nodes?: unknown[] }).nodes ?? [];
    for (const node of nodes) visitNode(node, insideNotice, neutral);
  };

  const visitNode = (raw: unknown, insideNotice: boolean, neutral: boolean) => {
    if (typeof raw !== 'object' || raw === null) return;
    const node = raw as Record<string, unknown>;
    const type = node.type;
    if (type === 'Text') {
      if (!insideNotice && !neutral && errorText(String(node.data ?? ''))) add(node.start as number | undefined, `error/notice text "${String(node.data).trim().slice(0, 80)}" must render through <Notice>`);
      return;
    }
    if (type === 'ExpressionTag') {
      if (!insideNotice && !neutral) {
        const hit = expressionError(node.expression);
        if (hit) add(node.start as number | undefined, `error/notice expression "${hit}" must render through <Notice>`);
      }
      return;
    }
    if (type === 'RegularElement') {
      const element = node as Record<string, unknown>;
      const role = attribute(element, 'role');
      if (role) {
        const value = role.value;
        const fixed = staticValue(value);
        const dynamic = fixed === undefined || /\b(alert|status)\b/i.test(fixed);
        if (dynamic && (!fixed || /\b(alert|status)\b/i.test(fixed))) add(role.start as number | undefined, `raw role="${fixed ?? '{dynamic}'}" must be emitted by <Notice>`);
        if (Array.isArray(value)) {
          for (const part of value) {
            if (typeof part === 'object' && part !== null && (part as { type?: string }).type === 'ExpressionTag') {
              const expression = (part as { expression?: unknown }).expression;
              const hit = expressionError(expression);
              const text = String(source.slice((expression as { start?: number })?.start ?? 0, (expression as { end?: number })?.end ?? 0));
              if (hit || /\b(alert|status)\b/i.test(text)) add(part.start as number | undefined, `dynamic role must be fixed by <Notice>`);
            }
          }
        }
      }
      const classAttr = attribute(element, 'class');
      if (classAttr) {
        const fixed = staticValue(classAttr.value);
        const tokens = (fixed ?? '').split(/\s+/).filter(Boolean);
        for (const token of tokens) {
          if (FORBIDDEN_CLASSES.has(token)) add(classAttr.start as number | undefined, `notice class "${token}" must render through <Notice>`);
        }
        if (fixed === undefined && Array.isArray(classAttr.value)) {
          for (const part of classAttr.value) {
            if (typeof part === 'object' && part !== null && (part as { type?: string }).type === 'ExpressionTag') {
              const hit = expressionError((part as { expression?: unknown }).expression);
              if (hit) add(part.start as number | undefined, `notice class expression "${hit}" must render through <Notice>`);
            }
          }
        }
      }
      for (const attr of (element.attributes as unknown[] | undefined) ?? []) {
        if (typeof attr === 'object' && attr !== null && (attr as { type?: string }).type === 'ClassDirective' && FORBIDDEN_CLASSES.has(String((attr as { name?: string }).name))) {
          add((attr as { start?: number }).start, `notice class directive "${String((attr as { name?: string }).name)}" must render through <Notice>`);
        }
      }
      // `data-label` marks a neutral measurement or data status, not a notice.
      visitFragment(element.fragment, insideNotice, neutral || attribute(element, 'data-label') !== undefined);
      return;
    }
    if (type === 'Component') {
      const component = node as Record<string, unknown>;
      if (component.name === 'Notice') {
        const idAttr = attribute(component, 'id');
        const id = staticValue(idAttr?.value);
        if (!idAttr) add(component.start as number | undefined, '<Notice> needs a static id from src/notices.json');
        else if (!id) add(idAttr.start as number | undefined, '<Notice> id must be a static string literal');
        else if (!entries[id]) add(idAttr.start as number | undefined, `<Notice id="${id}"> is not in src/notices.json`);
        else referenced?.add(id);
        visitFragment(component.fragment, true, false);
        return;
      }
      visitFragment(component.fragment, insideNotice, neutral);
      return;
    }
    if (type === 'IfBlock') {
      visitFragment(node.consequent, insideNotice, neutral);
      visitNode(node.alternate, insideNotice, neutral);
      return;
    }
    if (type === 'ElseBlock' || type === 'KeyBlock' || type === 'SnippetBlock') {
      visitFragment(type === 'SnippetBlock' ? node.body : node.fragment, insideNotice, neutral);
      return;
    }
    if (type === 'EachBlock') {
      visitFragment(node.body, insideNotice, neutral);
      visitFragment(node.fallback, insideNotice, neutral);
      return;
    }
    if (type === 'AwaitBlock') {
      visitFragment(node.pending, insideNotice, neutral);
      visitFragment(node.then, insideNotice, neutral);
      visitFragment(node.catch, insideNotice, neutral);
      return;
    }
    if (type === 'Fragment') visitFragment(node, insideNotice, neutral);
  };

  visitFragment(ast.fragment, false, false);
  for (const match of source.matchAll(/(?:data-notice["']?\s*[=:,]\s*["']|dataset\.notice\s*=\s*["'])([a-z0-9-]+)["']/g)) {
    const id = match[1];
    if (!entries[id]) add(match.index, `data-notice="${id}" is not in src/notices.json`);
    else referenced?.add(id);
  }
  return issues;
}

async function svelteFiles(dir: string): Promise<string[]> {
  const found: string[] = [];
  for (const entry of await readdir(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) found.push(...await svelteFiles(path));
    else if (entry.name.endsWith('.svelte')) found.push(path);
  }
  return found.sort();
}

export async function auditWorkspace(root = resolve(fileURLToPath(new URL('..', import.meta.url)))): Promise<{ issues: AuditIssue[]; entries: Record<string, NoticeEntry>; referenced: string[] }> {
  const catalogPath = join(root, 'src/notices.json');
  let raw: unknown;
  try {
    raw = JSON.parse(await readFile(catalogPath, 'utf8'));
  } catch (cause) {
    return { issues: [{ file: 'src/notices.json', line: 1, message: `cannot read catalog: ${cause instanceof Error ? cause.message : String(cause)}` }], entries: {}, referenced: [] };
  }
  const { entries, issues } = validateCatalog(raw);
  const referenced = new Set<string>();
  const files = await svelteFiles(join(root, 'src'));
  for (const path of files) {
    const file = relative(root, path).split('\\').join('/');
    if (file === NOTICE_COMPONENT || EXEMPT.has(file)) continue;
    issues.push(...auditSource(await readFile(path, 'utf8'), file, entries, referenced));
  }
  for (const id of Object.keys(entries)) {
    if (!referenced.has(id)) issues.push({ file: 'src/notices.json', line: 1, message: `${id}: catalog entry is not used by any <Notice>` });
  }
  return { issues, entries, referenced: [...referenced].sort() };
}

function lifetimeText(lifetime: NoticeLifetime): string {
  if (lifetime.kind === 'cause') return 'cause resolved';
  if (lifetime.kind === 'next-input') return 'next input';
  if (lifetime.kind === 'time') return `${lifetime.ms} ms`;
  return lifetime.triggers.map(trigger => trigger.kind === 'time' ? `${trigger.ms} ms` : 'next input').join(' or ');
}

async function main() {
  const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
  const { issues, entries } = await auditWorkspace(root);
  if (process.argv.includes('--list')) {
    console.log('| id | role | lifetime | disappears |');
    console.log('|---|---|---|---|');
    for (const [id, entry] of Object.entries(entries)) {
      console.log(`| ${id} | ${entry.role} | ${lifetimeText(entry.lifetime)} | ${entry.disappears.replaceAll('|', '\\|')} |`);
    }
    console.log(`\n${Object.keys(entries).length} notices; ${Object.values(entries).filter(entry => blank(entry.disappears)).length} without a lifetime condition.`);
  }
  for (const issue of issues) console.error(`${issue.file}:${issue.line}: ${issue.message}`);
  if (issues.length) {
    console.error(`\nNotice guard found ${issues.length} issue${issues.length === 1 ? '' : 's'}.`);
    process.exit(1);
  }
  if (!process.argv.includes('--list')) console.log(`Notice guard passed: ${Object.keys(entries).length} catalog entries, every notice has a lifetime.`);
}

if (import.meta.main) await main();
