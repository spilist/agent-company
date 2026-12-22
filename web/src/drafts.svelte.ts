import { SvelteMap } from 'svelte/reactivity';
import type { ImageRef } from './workspace.ts';

export type Held = { id: string; body: string; images: ImageRef[] };
export type Kept = { body: string; images: ImageRef[]; keeping?: Held; lost?: string };
type Upload = { index: number; total: number; problem: string };

export const composeKey = (actor: string, context: string) => actor === 'commander' ? `ac.compose.${context}` : `ac.compose.actor.${actor}.${context}`;
export const answerKey = (question: string) => `ac.answer.${question}`;

export function decode(raw: string | null): Kept {
  const { body, images, keeping, lost } = JSON.parse(raw ?? '{}');
  if ((keeping && !Array.isArray(keeping.images)) || (images !== undefined && !Array.isArray(images))) throw new Error('Invalid draft images');
  return { body: body ?? '', images: images ?? [], keeping, lost };
}
export function answerDraft(question: string, actor: string): Kept {
  const key = answerKey(question), apart = `ac.answer.images.${actor}.${question}`;
  const raw = localStorage.getItem(key), images = localStorage.getItem(apart);
  if (images === null && (!raw || raw.startsWith('{'))) try { return decode(raw || null); } catch {}
  const kept = { body: raw ?? '', images: JSON.parse(images ?? '[]') };
  keep(key, kept);
  localStorage.removeItem(apart);
  return kept;
}
export function keep(key: string, { body, images, keeping, lost }: Kept) {
  const record = body || images.length || keeping || lost ? JSON.stringify({ body, images, keeping, lost }) : null;
  if (record === null) localStorage.removeItem(key);
  else localStorage.setItem(key, record);
  return record;
}

export const uploads = new SvelteMap<string, Upload>();
const inputs = new Map<string, { count: () => number; add: (image: ImageRef) => void }>();
export function receive(key: string, input: { count: () => number; add: (image: ImageRef) => void }) {
  inputs.set(key, input);
  return () => { if (inputs.get(key) === input) inputs.delete(key); };
}
export async function attach(key: string, files: File[], upload: (file: File) => Promise<ImageRef>) {
  const total = files.length;
  let index = 0, problem = '';
  try {
    for (const file of files) {
      uploads.set(key, { index: ++index, total, problem });
      if ((inputs.get(key)?.count() ?? decode(localStorage.getItem(key)).images.length) >= 8) throw new Error(`${key.startsWith('ac.answer.') ? 'An answer' : 'A message'} can include up to eight images.`);
      const image = await upload(file), input = inputs.get(key);
      if (input) input.add(image);
      else { const kept = decode(localStorage.getItem(key)); keep(key, { ...kept, images: [...kept.images, image] }); }
    }
  } catch (e) { problem = e instanceof TypeError ? 'An image did not reach the workspace. Attach it again.' : e instanceof Error ? e.message : String(e); }
  if (!inputs.has(key)) keep(key, { ...decode(localStorage.getItem(key)), lost: problem || undefined });
  if (problem) uploads.set(key, { index: 0, total: 0, problem });
  else uploads.delete(key);
}
