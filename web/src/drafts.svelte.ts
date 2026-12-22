import { SvelteMap } from 'svelte/reactivity';
import type { ImageRef } from './workspace.ts';

export type Held = { id: string; body: string; images: ImageRef[] };
export type Kept = { body: string; images: ImageRef[]; keeping?: Held; lost?: string };
type Upload = { index: number; total: number; problem: string };

export const composeKey = (actor: string, context: string) => actor === 'commander' ? `ac.compose.${context}` : `ac.compose.actor.${actor}.${context}`;
const answers = 'ac.answer.';
export const answerKey = (question: string) => answers + question;
// An answer keeps its text and its images where earlier releases read them, so either release finds what the other left.
const beside = (key: string, actor: string) => key.startsWith(answers) ? ['images', 'held'].map(part => `${answers}${part}.${actor}.${key.slice(answers.length)}`) : [];
const put = (key: string, value: string | null) => { if (value) localStorage.setItem(key, value); else localStorage.removeItem(key); };

/** What is stored for one input, to notice that another tab changed it. */
export function record(key: string, actor: string) {
  const [images, held] = beside(key, actor);
  if (!images || !held) return localStorage.getItem(key);
  const stored = [key, images, held].map(at => localStorage.getItem(at) || null);
  return stored.some(Boolean) ? JSON.stringify(stored) : null;
}
export function read(key: string, actor: string): Kept {
  const [apart, held] = beside(key, actor);
  const { body, images, keeping, lost } = apart && held
    ? { ...JSON.parse(localStorage.getItem(held) ?? '{}'), body: localStorage.getItem(key), images: JSON.parse(localStorage.getItem(apart) ?? '[]') }
    : JSON.parse(localStorage.getItem(key) ?? '{}');
  if ((keeping && !Array.isArray(keeping.images)) || (images !== undefined && !Array.isArray(images))) throw new Error('Invalid draft images');
  return { body: body ?? '', images: images ?? [], keeping, lost };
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

export const uploads = new SvelteMap<string, Upload>();
const inputs = new Map<string, { count: () => number; add: (image: ImageRef) => void }>();
export function receive(key: string, input: { count: () => number; add: (image: ImageRef) => void }) {
  inputs.set(key, input);
  return () => { if (inputs.get(key) === input) inputs.delete(key); };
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
  if (!inputs.has(key)) keep(key, actor, { ...read(key, actor), lost: problem || undefined });
  if (problem) uploads.set(key, { index: 0, total: 0, problem });
  else uploads.delete(key);
}
