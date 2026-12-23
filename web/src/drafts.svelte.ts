import { SvelteMap } from 'svelte/reactivity';
import type { ImageRef, Outbox, Sent } from './workspace.ts';

export type Words = { body: string; images: ImageRef[] };
export type Held = Words & { id: string };
export type Kept = Words & { keeping?: Held; lost?: string; failed?: string };
type Input = { count: () => number; add: (image: ImageRef) => void; spend: (sent: Omit<Sent, 'key'>, done?: boolean) => void };
type Upload = { index: number; total: number; problem: string; kept?: boolean };

export const composeKey = (actor: string, context: string) => actor === 'commander' ? `ac.compose.${context}` : `ac.compose.actor.${actor}.${context}`;
const answers = 'ac.answer.';
const answersOf = (actor: string) => actor === 'commander' ? answers : `${answers}actor.${actor}.`;
export const answerKey = (question: string, actor: string) => answersOf(actor) + question;
const beside = (key: string, actor: string) => key.startsWith(answers) ? ['images', 'held'].map(part => `${answers}${part}.${actor}.${key.slice(answersOf(actor).length)}`) : [];
const put = (key: string, value: string | null) => { if (value) localStorage.setItem(key, value); else localStorage.removeItem(key); };

export function record(key: string, actor: string) {
  const [images, held] = beside(key, actor);
  if (!images || !held) return localStorage.getItem(key);
  const stored = [key, images, held].map(at => localStorage.getItem(at) || null);
  return stored.some(Boolean) ? JSON.stringify(stored) : null;
}
export function read(key: string, actor: string, stored = record(key, actor)): Kept {
  const parts = beside(key, actor).length ? JSON.parse(stored ?? '[]') : undefined;
  const { body, images, keeping, lost, failed } = parts ? { ...JSON.parse(parts[2] ?? '{}'), body: parts[0], images: JSON.parse(parts[1] ?? '[]') } : JSON.parse(stored ?? '{}');
  if ((keeping && !Array.isArray(keeping.images)) || (images !== undefined && !Array.isArray(images))) throw new Error('Invalid draft images');
  return { body: body ?? '', images: images ?? [], keeping, lost, failed };
}
export function readable(key: string, actor: string) {
  try { return read(key, actor); } catch { return; }
}
export function keep(key: string, actor: string, { body, images, keeping, lost, failed: reason }: Kept) {
  const failed = body || images.length || keeping ? reason : undefined;
  const [apart, held] = beside(key, actor);
  if (apart && held) {
    put(key, body);
    put(apart, images.length ? JSON.stringify(images) : null);
    put(held, keeping || lost || failed ? JSON.stringify({ keeping, lost, failed }) : null);
  } else put(key, body || images.length || keeping || lost ? JSON.stringify({ body, images, keeping, lost, failed }) : null);
  tell();
  return record(key, actor);
}

const told = new SvelteMap<string, number>();
let changes = 0;
const tell = () => { told.set('', ++changes); };
const saw = () => told.get('');

export const recorded = (outbox: Outbox) => (id: string) => outbox.posted(id) || outbox.items.some(item => item.id === id) || (!outbox.writes.has(id) && outbox.outgoing.some(item => item.id === id));
export function words({ body, images, keeping }: Kept, known: (id: string) => boolean): Words {
  const held = keeping && !known(keeping.id) ? keeping : undefined;
  return { body: [held?.body, body].filter(Boolean).join('\n'), images: [...held?.images ?? [], ...images] };
}
export function unsent(key: string, actor: string, known: (id: string) => boolean = () => false) {
  saw();
  const kept = readable(key, actor);
  if (!kept) return true;
  const { body, images } = words(kept, known);
  return !!body.trim() || images.length > 0;
}
/** Whether a composer keeps text on this device for the identity, under the keys Composer gives it. */
export function composing(actor: string) {
  try { return Object.keys(localStorage).some(key => !key.includes('.report.') && unsent(key, actor) && (actor === 'commander' ? key.startsWith('ac.compose.') && !key.startsWith('ac.compose.actor.') : key.startsWith(`ac.compose.actor.${actor}.`))); }
  catch { return false; /* @recovery Without storage nothing is kept on this device. */ }
}
export function lostImage(key: string, actor: string) {
  saw();
  return readable(key, actor)?.lost ?? '';
}
export function recordsUnder(prefix: string) {
  saw();
  return Object.keys(localStorage).filter(key => key.startsWith(prefix));
}
export function giveBack(key: string, actor: string, failed: string, held?: Held) {
  const kept = readable(key, actor);
  if (inputs.has(key) || !kept || (held && kept.keeping?.id !== held.id)) return;
  try { keep(key, actor, { ...kept, ...(held ? { ...words(kept, () => false), keeping: undefined } : {}), failed }); }
  catch { return; }
}
export function forgetHeld(id: string) {
  for (const key of Object.keys(localStorage)) {
    if (!key.startsWith('ac.compose.') && !key.startsWith(`${answers}held.`)) continue;
    try {
      const { keeping, ...rest } = JSON.parse(localStorage.getItem(key) ?? '{}');
      if (keeping?.id === id) put(key, rest.body || rest.images?.length || rest.lost ? JSON.stringify(rest) : null);
    } catch { continue; }
  }
  tell();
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
  let index = 0, problem = '', cut = false;
  try {
    for (const file of files) {
      uploads.set(key, { index: ++index, total, problem });
      if ((inputs.get(key)?.count() ?? read(key, actor).images.length) >= 8) throw new Error(`${key.startsWith(answers) ? 'An answer' : 'A message'} can include up to eight images.`);
      const image = await upload(file), input = inputs.get(key);
      if (input) input.add(image);
      else { const kept = read(key, actor); keep(key, actor, { ...kept, images: [...kept.images, image] }); }
    }
  } catch (e) { cut = e instanceof TypeError; problem = e instanceof TypeError ? 'An image did not reach the workspace. Attach it again.' : e instanceof Error ? e.message : String(e); }
  const unseen = !inputs.has(key), kept = unseen ? readable(key, actor) : undefined;
  if (kept) keep(key, actor, { ...kept, lost: problem || undefined });
  if (problem) uploads.set(key, { index: 0, total: 0, problem, kept: unseen || cut });
  else uploads.delete(key);
}
