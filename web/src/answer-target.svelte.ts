import { getContext, tick } from 'svelte';
import { covers } from './boardScope.ts';
import { answerKey, composeKey, keep, read, readable, uploads } from './drafts.svelte.ts';
import { attachments, type ImageRef, type Outbox, type Question, type SavedSubmission, type Submit, type Workspace } from './workspace.ts';

type Words = { body: string; images: ImageRef[] };
type Input = { words: () => Words; spend: (sent: Words, done?: boolean) => void; stow: () => Promise<void>; focus: () => void };
type Source = { data: Workspace; thread: string; send: Submit; outbox: Outbox; pending: SavedSubmission | null };

const memory = (thread: string) => `ac.target.${thread}`;
export const chosen = (thread: string) => sessionStorage.getItem(memory(thread));

export class AnswerTarget {
  id = $state('');
  problem = $state('');
  sending = $state('');
  typing = $state(false);
  settling = $state(false);
  returned = $state(false);
  edited = false;
  input = $state<Input>();
  private calm = () => {};
  private readonly source: () => Source;
  constructor(source: () => Source, asked?: string) {
    this.source = source;
    this.id = [asked, chosen(source().thread)].find(id => this.asked.some(q => q.id === id && (q.state === 'yours' || this.left(q)))) ?? '';
    if (this.id || chosen(source().thread) === null) this.remember();
    this.settle();
  }
  private get asked() { return this.source().data.questions.filter(q => q.thread === this.source().thread); }
  private left(q: Question) {
    if (this.sending === q.id) return false;
    const kept = readable(answerKey(q.id), this.source().outbox.actor);
    if (!kept) return true;
    const { images } = kept, text = kept.body.trim();
    if (!text && !images.length) return false;
    const sent = q.answer && this.source().data.comments.find(c => c.id === q.answer);
    return !(sent && (sent.body === text || sent.body.endsWith(`\n\n${text}`)) && images.every(image => sent.images.some(one => one.id === image.id)));
  }
  private remember() { sessionStorage.setItem(memory(this.source().thread), this.id); }
  private settle() {
    this.calm();
    this.settling = true; this.edited = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const frame = requestAnimationFrame(() => { timer = setTimeout(() => { this.settling = false; }, 500); });
    this.calm = () => { cancelAnimationFrame(frame); clearTimeout(timer); };
  }

  get question() { return this.asked.find(q => q.id === this.id); }
  get open() { return this.asked.findLast(q => q.state === 'yours'); }
  get replacement() {
    let next = this.question;
    while (next?.superseded_by) { const id: string = next.superseded_by; next = this.asked.find(q => q.id === id); }
    return next?.id !== this.id && next?.state === 'yours' ? next : undefined;
  }
  get closed() {
    const { pending } = this.source();
    return !!this.id && this.question?.state !== 'yours' && !this.sending && !(pending && !pending.committed && pending.input.command.question === this.id);
  }
  get offered() { const { data, thread } = this.source(); return this.id ? undefined : this.open ?? (covers(data, thread) ? this.asked.findLast(q => this.left(q)) : undefined); }
  waits(question?: Question) {
    const { outbox, thread } = this.source(), message = composeKey(outbox.actor, `thread.${thread}`), upload = uploads.get(question ? answerKey(question.id) : message);
    if (upload?.problem) return ' · needs a look';
    if (upload) return ' · not sent yet';
    const kept = readable(question ? answerKey(question.id) : message, outbox.actor);
    if (!kept) return ' · needs a look';
    return (question ? this.left(question) : kept.body.trim() || kept.images.length) ? ' · not sent yet' : '';
  }

  async aim(id = '', carry = false) {
    if (id === this.id || (carry && uploads.get(answerKey(this.id))?.total)) return;
    const words = carry ? this.input?.words() : undefined;
    try {
      if (words?.body || words?.images.length) {
        const { actor } = this.source().outbox, there = read(answerKey(id), actor);
        keep(answerKey(id), actor, { ...there, body: [there.body, words.body].filter(Boolean).join('\n'), images: [...there.images, ...words.images] });
      }
      if (words) this.input?.spend(words);
      await this.input?.stow();
    } catch { this.problem = 'This browser could not keep your words for the other input. They are still here.'; return; }
    this.id = id; this.problem = ''; this.returned = false;
    this.remember();
    if (!id && new URLSearchParams(location.search).has('decision')) history.replaceState(history.state, '', location.pathname);
    this.settle();
    await tick();
    this.input?.focus();
  }

  async answer(option = '', question = this.question) {
    if (!question || this.sending) return;
    const { data, outbox } = this.source(), aimed = question.id === this.id;
    if (!aimed && (this.left(question) || uploads.has(answerKey(question.id)))) {
      await this.aim(question.id);
      this.problem = 'What you wrote here goes with your choice. Check it, then choose again.';
      return;
    }
    const words = aimed ? this.input?.words() : undefined;
    const sent = await this.post(question.id, { operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body: option ? [option, words?.body.trim()].filter(Boolean).join('\n\n') : words?.body }, words);
    if (!sent && !outbox.locked && data.questions.find(q => q.id === question.id)?.state === 'yours') this.problem = 'The workspace refused it; read the current conversation before trying again.';
  }
  async comment(note = false) {
    const words = this.input?.words();
    if (words && !this.sending) await this.post(this.id, { operation: 'comment', ...(note ? { opinion_only: true } : {}), thread: this.source().thread, body: words.body.trim() }, words);
  }
  private async post(question: string, command: Record<string, unknown>, words?: Words) {
    this.problem = ''; this.sending = question;
    let sent = false;
    try {
      sent = await this.source().send({ ...command, ...attachments(words?.images ?? []) }, undefined, words && { key: answerKey(question), ...words });
      if (sent) this.settle();
    } finally { this.sending = ''; }
    if (sent) { await this.finish(command); this.input?.focus(); }
    return sent;
  }
  async finish(command: Record<string, unknown>) {
    if (this.sending || !this.id || (command.question !== this.id && !this.closed) || uploads.has(answerKey(this.id))) return;
    const words = this.input?.words();
    if (words && !words.body.trim() && !words.images.length) {
      await this.aim();
      const left = this.input?.words();
      this.returned = !this.id && !!(left?.body.trim() || left?.images.length || this.source().outbox.items.length);
    }
  }
  leave() {
    this.calm();
    if (this.id && !(this.question && this.left(this.question))) sessionStorage.removeItem(memory(this.source().thread));
  }
}
export const answerTarget = () => getContext<AnswerTarget | undefined>(AnswerTarget);
