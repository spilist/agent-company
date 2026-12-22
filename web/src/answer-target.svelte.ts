import { getContext, tick } from 'svelte';
import { answerDraft, answerKey, composeKey, keep, uploads } from './drafts.svelte.ts';
import { attachments, type ImageRef, type Outbox, type Question, type SavedSubmission, type Submit, type Workspace } from './workspace.ts';

type Words = { body: string; images: ImageRef[] };
type Input = { words: () => Words; spend: (sent: Words, done?: boolean) => void; stow: () => Promise<void>; focus: () => void };
type Source = { data: Workspace; thread: string; send: Submit; outbox: Outbox; pending: SavedSubmission | null };

export class AnswerTarget {
  id = $state('');
  problem = $state('');
  sending = $state(false);
  typing = $state(false);
  input = $state<Input>();
  private readonly source: () => Source;
  constructor(source: () => Source, asked?: string) {
    this.source = source;
    this.id = [asked, sessionStorage.getItem(this.memory)].find(id => this.asked.some(q => q.id === id && (q.state === 'yours' || this.left(q)))) ?? '';
    this.remember();
  }
  private get memory() { return `ac.target.${this.source().thread}`; }
  private get asked() { return this.source().data.questions.filter(q => q.thread === this.source().thread); }
  private left(q: Question) { const kept = answerDraft(q.id, this.source().outbox.actor); return !!kept.body.trim() || kept.images.length > 0; }
  private remember() { if (this.id) sessionStorage.setItem(this.memory, this.id); else sessionStorage.removeItem(this.memory); }

  get question() { return this.asked.find(q => q.id === this.id); }
  get open() { return this.asked.findLast(q => q.state === 'yours'); }
  get closed() {
    const { pending } = this.source();
    return !!this.id && this.question?.state !== 'yours' && !this.sending && !(pending && !pending.committed && pending.input.command.question === this.id);
  }
  get offered() { return this.id ? undefined : this.open ?? this.asked.findLast(q => this.left(q)); }
  waits(question?: Question) {
    const { outbox, thread } = this.source(), upload = uploads.get(question ? answerKey(question.id) : composeKey(outbox.actor, `thread.${thread}`));
    if (upload?.problem) return ' · needs a look';
    if (upload) return ' · not sent yet';
    if (question) return this.left(question) ? ' · not sent yet' : '';
    try { const { body, images } = JSON.parse(localStorage.getItem(composeKey(outbox.actor, `thread.${thread}`)) ?? '{}'); return body?.trim() || images?.length ? ' · not sent yet' : ''; }
    catch { return ' · needs a look'; }
  }

  async aim(id = '', carry = false) {
    if (id === this.id) return;
    const words = carry ? this.input?.words() : undefined;
    if (words) this.input?.spend(words);
    await this.input?.stow();
    if (words?.body || words?.images.length) {
      const there = answerDraft(id, this.source().outbox.actor);
      keep(answerKey(id), { ...there, body: [there.body, words.body].filter(Boolean).join('\n'), images: [...there.images, ...words.images] });
    }
    this.id = id; this.problem = '';
    this.remember();
    await tick();
    this.input?.focus();
  }

  async answer(option = '', question = this.question) {
    if (!question) return;
    const { data, send, outbox } = this.source(), aimed = question.id === this.id;
    if (!aimed && (this.left(question) || uploads.has(answerKey(question.id)))) {
      await this.aim(question.id);
      this.problem = 'What you wrote here goes with your choice. Check it, then choose again.';
      return;
    }
    const words = aimed ? this.input?.words() : undefined, images = words?.images ?? [];
    this.problem = ''; this.sending = true;
    const sent = await send({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body: option ? [option, words?.body.trim()].filter(Boolean).join('\n\n') : words?.body, ...attachments(images) }).finally(() => { this.sending = false; });
    if (sent) { if (words) this.input?.spend(words, true); if (aimed) await this.settled(); }
    else if (!outbox.locked && data.questions.find(q => q.id === question.id)?.state === 'yours') this.problem = 'The workspace refused it; read the current conversation before trying again.';
  }
  private async settled() { if (!this.input?.words().body.trim()) await this.aim(); }

  async comment(note = false) {
    const words = this.input?.words();
    if (!words) return;
    this.problem = ''; this.sending = true;
    const sent = await this.source().send({ operation: 'comment', ...(note ? { opinion_only: true } : {}), thread: this.source().thread, body: words.body.trim(), ...attachments(words.images) }).finally(() => { this.sending = false; });
    if (sent) { this.input?.spend(words, true); return true; }
  }
  async asMessage() { if (await this.comment()) await this.aim(); }

  async confirmed(command: Record<string, unknown>) {
    const words = this.input?.words(), text = words?.body.trim(), body = String(command.body ?? '');
    if (!this.id || !words || this.sending || !(body === text || (command.question === this.id && (!text || body.endsWith(`\n\n${text}`))))) return;
    this.input?.spend(words);
    if (command.question === this.id) await this.aim();
  }
  leave() { if (this.question && !this.left(this.question)) sessionStorage.removeItem(this.memory); }
}
export const answerTarget = () => getContext<AnswerTarget | undefined>(AnswerTarget);
