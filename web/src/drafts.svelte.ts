import { SvelteMap } from 'svelte/reactivity';
import type { ImageRef, Sent } from './workspace.ts';

export type Held = { id: string; body: string; images: ImageRef[] };
export type Kept = { body: string; images: ImageRef[]; keeping?: Held; lost?: string };
type Input = { count: () => number; add: (image: ImageRef) => void; spend: (sent: Omit<Sent, 'key'>, done?: boolean) => void };
type Upload = { index: number; total: number; problem: string };

export const composeKey = (actor: string, context: string) => actor === 'commander' ? `ac.compose.${context}` : `ac.compose.actor.${actor}.${context}`;
const answers = 'ac.answer.';
export const answerKey = (question: string) => answers + question;
const beside = (key: string, actor: string) => key.startsWith(answers) ? ['images', 'held'].map(part => `${answers}${part}.${actor}.${key.slice(answers.length)}`) : [];
const put = (key: string, value: string | null) => { if (value) localStorage.setItem(key, value); else localStorage.removeItem(key); };

export function record(key: string, actor: string) {
  const [images, held] = beside(key, actor);
  if (!images || !held) return localStorage.getItem(key);
  const stored = [key, images, held].map(at => localStorage.getItem(at) || null);
  return stored.some(Boolean) ? JSON.stringify(stored) : null;
}
export function read(key: string, actor: string, stored = record(key, actor)): Kept {
  const parts = beside(key, actor).length ? JSON.parse(stored ?? '[]') : undefined;
  const { body, images, keeping, lost } = parts ? { ...JSON.parse(parts[2] ?? '{}'), body: parts[0], images: JSON.parse(parts[1] ?? '[]') } : JSON.parse(stored ?? '{}');
  if ((keeping && !Array.isArray(keeping.images)) || (images !== undefined && !Array.isArray(images))) throw new Error('Invalid draft images');
  return { body: body ?? '', images: images ?? [], keeping, lost };
}
export function readable(key: string, actor: string) {
  try { return read(key, actor); } catch { return; }
}
export function keep(key: string, actor: string, { body, images, keeping, lost }: Kept) {
  const [apart, held] = beside(key, actor);
  if (apart && held) {
    put(key, body);
    put(apart, images.length ? JSON.stringify(images) : null);
    put(held, keeping || lost ? JSON.stringify({ keeping, lost }) : null);
  } else put(key, body || images.length || keeping || lost ? JSON.stringify({ body, images, keeping, lost }) : null);
  return record(key, actor);
}

export function gather(key: string, actor: string, left: (held: Held) => boolean) {
  for (const reply of Object.keys(localStorage).filter(name => name.startsWith(`${key}.report.`))) {
    const words = readable(reply, actor), kept = readable(key, actor);
    if (!words || !kept) continue;
    const held = words.keeping && left(words.keeping) ? words.keeping : undefined;
    keep(key, actor, { ...kept, body: [kept.body, held?.body, words.body].filter(Boolean).join('\n'), images: [...kept.images, ...held?.images ?? [], ...words.images] });
    localStorage.removeItem(reply);
  }
}

export const uploads = new SvelteMap<string, Upload>();
const inputs = new Map<string, Input>();
export function receive(key: string, input: Input) {
  inputs.set(key, input);
  return () => { if (inputs.get(key) === input) inputs.delete(key); };
}
export function spend({ key, ...sent }: Sent, actor: string) {
  const input = inputs.get(key);
  if (input) { input.spend(sent, true); return; }
  const kept = readable(key, actor);
  if (kept) keep(key, actor, { ...kept, body: kept.body === sent.body ? '' : kept.body, images: kept.images.filter(image => !sent.images.some(one => one.id === image.id)) });
}
export async function attach(key: string, actor: string, files: File[], upload: (file: File) => Promise<ImageRef>) {
  const total = files.length;
  let index = 0, problem = '';
  try {
    for (const file of files) {
      uploads.set(key, { index: ++index, total, problem });
      if ((inputs.get(key)?.count() ?? read(key, actor).images.length) >= 8) throw new Error(`${key.startsWith(answers) ? 'An answer' : 'A message'} can include up to eight images.`);
      const image = await upload(file), input = inputs.get(key);
      if (input) input.add(image);
      else { const kept = read(key, actor); keep(key, actor, { ...kept, images: [...kept.images, image] }); }
    }
  } catch (e) { problem = e instanceof TypeError ? 'An image did not reach the workspace. Attach it again.' : e instanceof Error ? e.message : String(e); }
  const kept = inputs.has(key) ? undefined : readable(key, actor);
  if (kept) keep(key, actor, { ...kept, lost: problem || undefined });
  if (problem) uploads.set(key, { index: 0, total: 0, problem });
  else uploads.delete(key);
}
