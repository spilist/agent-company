import { getContext, tick } from 'svelte';
import { answerKey, composeKey, keep, read, uploads } from './drafts.svelte.ts';
import { attachments, type ImageRef, type Outbox, type Question, type SavedSubmission, type Submit, type Workspace } from './workspace.ts';

type Words = { body: string; images: ImageRef[] };
type Input = { words: () => Words; spend: (sent: Words, done?: boolean) => void; stow: () => Promise<void>; focus: () => void };
type Source = { data: Workspace; thread: string; send: Submit; outbox: Outbox; pending: SavedSubmission | null };

const memory = (thread: string) => `ac.target.${thread}`;
/** What the person last turned this conversation's input to: a decision, '' for a message, or null when it was never open or a decision was left with nothing written. */
export const chosen = (thread: string) => sessionStorage.getItem(memory(thread));

export class AnswerTarget {
  id = $state('');
  problem = $state('');
  sending = $state('');
  typing = $state(false);
  /** Set while a second tap of the same finger could still land: what appears under it must not send. */
  settling = $state(false);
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
  private kept(q: Question) { return read(answerKey(q.id), this.source().outbox.actor); }
  /** Whether words written for this decision were never sent; an answer already recorded with them was. */
  private left(q: Question) {
    if (this.sending === q.id) return false;
    const { body, images } = this.kept(q), text = body.trim();
    if (!text && !images.length) return false;
    const sent = q.answer && this.source().data.comments.find(c => c.id === q.answer);
    return !(sent && (sent.body === text || sent.body.endsWith(`\n\n${text}`)) && images.every(image => sent.images.some(one => one.id === image.id)));
  }
  private remember() { sessionStorage.setItem(memory(this.source().thread), this.id); }
  private settle() {
    this.calm();
    this.settling = true;
    // Counted from when the change is on the screen, so a slow device waits as long.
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
  get offered() { return this.id ? undefined : this.open ?? this.asked.findLast(q => this.left(q)); }
  waits(question?: Question) {
    const { outbox, thread } = this.source(), message = composeKey(outbox.actor, `thread.${thread}`), upload = uploads.get(question ? answerKey(question.id) : message);
    if (upload?.problem) return ' · needs a look';
    if (upload) return ' · not sent yet';
    if (question) return this.left(question) ? ' · not sent yet' : '';
    try { const { body, images } = read(message, outbox.actor); return body.trim() || images.length ? ' · not sent yet' : ''; }
    catch { return ' · needs a look'; }
  }

  /** Only a person's own press calls this. Reload and Back then find that choice, not the decision the address named. */
  async aim(id = '', carry = false) {
    if (id === this.id) return;
    const words = carry ? this.input?.words() : undefined;
    if (words) this.input?.spend(words);
    await this.input?.stow();
    if (words?.body || words?.images.length) {
      const { actor } = this.source().outbox, there = read(answerKey(id), actor);
      keep(answerKey(id), actor, { ...there, body: [there.body, words.body].filter(Boolean).join('\n'), images: [...there.images, ...words.images] });
    }
    this.id = id; this.problem = '';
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
    try {
      const sent = await this.source().send({ ...command, ...attachments(words?.images ?? []) });
      if (sent) {
        if (words) this.spend(question, words);
        this.settle();
      }
      return sent;
    } finally { this.sending = ''; }
  }
  /** Sent words leave the decision they were written for, also when the input has turned away since. */
  private spend(question: string, sent: Words) {
    if (question === this.id) { this.input?.spend(sent, true); return; }
    const { actor } = this.source().outbox, kept = read(answerKey(question), actor);
    if (kept.body === sent.body) keep(answerKey(question), actor, { ...kept, body: '', images: kept.images.filter(image => !sent.images.some(one => one.id === image.id)) });
  }

  /** A send whose receipt was lost is now recorded: its words leave the decision they were written for. */
  confirmed(command: Record<string, unknown>) {
    if (this.sending) return;
    const body = String(command.body ?? ''), images = (command.images as string[] | undefined) ?? [];
    for (const q of this.asked) {
      const words = q.id === this.id ? this.input?.words() : this.kept(q), text = words?.body.trim();
      if (!words || !words.images.every(image => images.includes(image.id))) continue;
      if (command.question ? command.question === q.id && (!text || body === text || body.endsWith(`\n\n${text}`)) : body === text && words.images.length === images.length) this.spend(q.id, words);
    }
  }
  leave() {
    this.calm();
    if (this.id && !(this.question && this.left(this.question))) sessionStorage.removeItem(memory(this.source().thread));
  }
}
export const answerTarget = () => getContext<AnswerTarget | undefined>(AnswerTarget);
