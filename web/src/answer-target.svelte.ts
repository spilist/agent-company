import { getContext, tick } from 'svelte';
import { covers } from './boardScope.ts';
import { answerKey, composeKey, keep, lostImage, read, readable, recorded, recordsUnder, unsent, uploads, words as wordsOf, type Words } from './drafts.svelte.ts';
import { oneLine } from './messageText.ts';
import { attachments, type Outbox, type Question, type SavedSubmission, type Submit, type Workspace } from './workspace.ts';

type Input = { words: () => Words; spend: (sent: Words, done?: boolean) => void; stow: () => Promise<void>; focus: () => void };
type Source = { data: Workspace; thread: string; send: Submit; outbox: Outbox; pending: SavedSubmission | null };

const report = 'report:', reports = '.report.';
const unsaved = 'What you wrote here is still being saved. Choose again when that is done.';
const unsettled = 'Retry the saved submission first.';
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
    this.id = [this.asked.some(q => q.id === asked) ? asked : '', chosen(source().thread)].find(id => id && (this.asked.some(q => q.id === id && q.state === 'yours') || this.reported(id) || this.left(id))) ?? '';
    if (this.id || chosen(source().thread) === null) this.remember();
    this.settle();
  }
  private get asked() { return this.source().data.questions.filter(q => q.thread === this.source().thread); }
  private reported(id: string) { return id.startsWith(report) ? this.source().data.journal.tasks.flatMap(task => task.reports).find(r => r.id === id.slice(report.length)) : undefined; }
  left(id: string) {
    if (id && this.sending === id) return false;
    const { data, outbox } = this.source(), key = this.key(id), known = recorded(outbox);
    if (!unsent(key, outbox.actor, known)) return false;
    const kept = readable(key, outbox.actor), answer = this.asked.find(q => q.id === id)?.answer, sent = answer && data.comments.find(c => c.id === answer);
    if (!kept || !sent) return true;
    const { body, images } = wordsOf(kept, known), text = body.trim();
    return !(sent && (sent.body === text || sent.body.endsWith(`\n\n${text}`)) && images.every(image => sent.images.some(one => one.id === image.id)));
  }
  private remember() { sessionStorage.setItem(memory(this.source().thread), this.id); }
  settle() {
    this.calm();
    this.settling = true; this.edited = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const frame = requestAnimationFrame(() => { timer = setTimeout(() => { this.settling = false; }, 500); });
    this.calm = () => { cancelAnimationFrame(frame); clearTimeout(timer); };
  }

  static of(id: string) { return report + id; }
  get report() { return this.id.startsWith(report) ? this.id.slice(report.length) : ''; }
  key(id = this.id) {
    const { outbox, thread } = this.source(), message = composeKey(outbox.actor, `thread.${thread}`);
    return id.startsWith(report) ? message + reports + id.slice(report.length) : id ? answerKey(id, outbox.actor) : message;
  }
  about(id = this.id) { return oneLine(this.reported(id)?.summary ?? this.asked.find(q => q.id === id)?.body ?? id.replace(report, '')); }
  get question() { return this.asked.find(q => q.id === this.id); }
  get open() { return this.asked.findLast(q => q.state === 'yours'); }
  get replacement() {
    let next = this.question;
    while (next?.superseded_by) { const id: string = next.superseded_by; next = this.asked.find(q => q.id === id); }
    return next?.id !== this.id && next?.state === 'yours' ? next : undefined;
  }
  get closed() {
    const { pending } = this.source();
    return !!this.id && !this.report && this.question?.state !== 'yours' && !this.sending && !(pending && !pending.committed && pending.input.command.question === this.id);
  }
  get offered() {
    const { data, thread } = this.source(), open = this.id ? undefined : this.open?.id, whole = covers(data, thread), under = this.key('') + reports;
    const known = (q: Question) => whole || !q.answer || data.comments.some(c => c.id === q.answer && !c.preview);
    const closed = this.asked.filter(q => q.id !== this.id && q.id !== open && known(q) && this.left(q.id));
    const filed = data.journal.tasks.flatMap(task => task.reports.map(one => report + one.id));
    const replies = recordsUnder(under).map(key => report + key.slice(under.length)).filter(id => id !== this.id && this.waits(id)).sort((a, b) => filed.indexOf(a) - filed.indexOf(b));
    return [
      ...(open ? [{ id: open, label: 'Answer the decision', saved: false }] : []),
      ...closed.map(q => ({ id: q.id, label: q.state === 'yours' ? 'Answer the decision' : 'Words for a closed decision', saved: q.id !== this.open?.id })),
      ...replies.map(id => ({ id, label: 'Reply on a report', saved: true })),
    ];
  }
  waits(id = '') {
    const { actor } = this.source().outbox, key = this.key(id), upload = uploads.get(key);
    if (upload?.problem || (!upload && lostImage(key, actor)) || !readable(key, actor)) return ' · needs a look';
    return upload || this.left(id) ? ' · not sent yet' : '';
  }

  private held(id: string) {
    const { outbox } = this.source(), key = this.key(id), writing = readable(key, outbox.actor)?.keeping;
    if (outbox.held(key)) this.problem = unsettled;
    else if (writing && outbox.writes.has(writing.id)) this.problem = unsaved;
    else return false;
    return true;
  }

  async aim(id = '', carry = false) {
    if (id === this.id || (carry && (uploads.get(this.key())?.total || this.held(this.id)))) return;
    const words = carry ? this.input?.words() : undefined;
    try {
      if (words?.body || words?.images.length) {
        const { actor } = this.source().outbox, there = read(this.key(id), actor);
        try { keep(this.key(id), actor, { ...there, body: [there.body, words.body].filter(Boolean).join('\n'), images: [...there.images, ...words.images] }); }
        catch (error) { keep(this.key(id), actor, there); throw error; }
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
    const key = this.key(question.id), held = readable(key, outbox.actor)?.keeping, saving = held && !recorded(outbox)(held.id);
    if (saving || (!aimed && (this.left(question.id) || uploads.get(key)?.total || lostImage(key, outbox.actor)))) {
      await this.aim(question.id);
      this.problem = held && outbox.writes.has(held.id) ? unsaved : 'What you wrote here goes with your choice. Check it, then choose again.';
      return;
    }
    const words = aimed ? this.input?.words() : undefined;
    const sent = await this.post(question.id, { operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body: option ? [option, words?.body.trim()].filter(Boolean).join('\n\n') : words?.body }, words);
    if (!sent && !this.problem && !outbox.locked && data.questions.find(q => q.id === question.id)?.state === 'yours') this.problem = 'The workspace refused it; read the current conversation before trying again.';
  }
  async comment(note = false) {
    const words = this.input?.words();
    if (words && !this.sending) await this.post(this.id, { operation: 'comment', ...(note ? { opinion_only: true } : {}), thread: this.source().thread, body: words.body.trim() }, words);
  }
  private async post(question: string, command: Record<string, unknown>, words?: Words) {
    this.problem = '';
    if (this.held(question)) return false;
    this.sending = question;
    let sent = false;
    try {
      sent = await this.source().send({ ...command, ...attachments(words?.images ?? []) }, undefined, words && { key: this.key(question), ...words });
      if (sent) this.settle();
    } finally { this.sending = ''; }
    if (sent) { await this.finish(command); this.input?.focus(); }
    return sent;
  }
  async finish(command: Record<string, unknown>) {
    if (this.sending || !this.id || (command.question !== this.id && !this.closed) || uploads.has(this.key())) return;
    const words = this.input?.words();
    if (words && !words.body.trim() && !words.images.length) {
      await this.aim();
      const left = this.input?.words();
      this.returned = !this.id && !!(left?.body.trim() || left?.images.length || this.source().outbox.items.length);
    }
  }
  saved() { if (this.problem === unsaved) this.problem = ''; }
  settled() { if (this.problem === unsettled) this.problem = ''; }
  leave() {
    this.calm();
    if (this.id && !this.left(this.id)) sessionStorage.removeItem(memory(this.source().thread));
  }
}
export const answerTarget = () => getContext<AnswerTarget | undefined>(AnswerTarget);
