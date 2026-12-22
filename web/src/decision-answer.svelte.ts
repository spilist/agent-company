import { getContext } from 'svelte';
import type AnswerInput from './AnswerInput.svelte';
import { attachments, type Draft, type ImageRef, type Listing, type Outbox, type Question, type Submit } from './workspace.ts';

type Source = { question: Question; data: Listing; send: Submit; disabled: boolean; unconfirmed: () => boolean; upload: (file: File) => Promise<ImageRef> };

export class DecisionAnswer {
  answer = $state('');
  composing = $state('');
  draft = $state('');
  images = $state<ImageRef[]>([]);
  uploading = $state(false);
  posting = $state(false);
  uploadTotal = $state(0);
  uploadIndex = $state(0);
  problem = $state('');
  loaded = $state(false);
  input = $state<AnswerInput>();
  keyboard = $state(false);
  closing = false;
  constructor(private readonly source: () => Source) {}

  get question() { return this.source().question; }
  get disabled() { return this.source().disabled || this.posting; }
  get over() { return this.question.state !== 'yours'; }
  get unsent() { return !!this.answer.trim() || !!this.composing || this.images.length > 0; }
  get waits() { return this.problem ? 'needs a look' : this.unsent || this.uploading ? 'not sent yet' : ''; }
  get cannotPost() { return this.disabled || this.uploading || !this.unsent; }

  async respond(body: string) {
    const { question, data, send, unconfirmed } = this.source();
    this.problem = ''; this.closing = true;
    if (await send({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body, ...attachments(this.images) })) {
      if (this.answer === body) { this.answer = ''; this.draft = ''; localStorage.setItem(`ac.answer.${question.id}`, ''); }
      this.images = [];
    } else if (!unconfirmed()) {
      this.closing = false;
      const fresh = data.questions.find(q => q.id === question.id);
      this.problem = fresh?.state === 'stale' ? 'This question\'s premise changed; open the conversation and wait for the new question.'
        : 'The workspace refused it; read the current conversation before trying again.';
    }
  }

  async respondWithSelection(option: string) {
    this.input?.flush();
    const opinion = this.answer.trim();
    await this.respond(opinion ? `${option}\n\n${opinion}` : option);
  }

  async postComment(opinionOnly: boolean, send: (command: Draft['command']) => Promise<boolean> = this.source().send) {
    const { question } = this.source();
    if (this.uploading) return false;
    this.problem = '';
    this.input?.flush();
    const submitted = this.answer;
    const attached = this.images;
    const opinion = submitted.trim();
    if (!opinion && !attached.length) return true;
    this.posting = true;
    const sent = await send({ operation: 'comment', ...(opinionOnly ? { opinion_only: true } : {}), thread: question.thread, body: opinion, ...attachments(attached) }).finally(() => { this.posting = false; });
    if (sent) {
      if (this.answer === submitted && !this.composing) {
        this.input?.hide();
        this.answer = ''; this.draft = ''; localStorage.setItem(`ac.answer.${question.id}`, '');
      }
      this.images = this.images.filter(image => !attached.includes(image));
    }
    return sent;
  }

  confirmed(command: Record<string, unknown>) {
    if (this.posting || this.composing) return;
    const sent = String(command.body ?? '').trim(), words = this.answer.trim();
    if (words && (sent === words || sent.endsWith(`\n\n${words}`))) { this.answer = ''; this.draft = ''; }
    const images = Array.isArray(command.images) ? command.images : [];
    if (this.images.some(image => images.includes(image.id))) this.images = this.images.filter(image => !images.includes(image.id));
  }

  async writeDown(outbox: Outbox) {
    if (!this.unsent) return false;
    const kept = await this.postComment(false, command => outbox.write(command));
    if (!kept && !this.uploading) this.problem = `Not written; your answer is still here. ${outbox.reason}`;
    return kept;
  }

  sendAll(outbox: Outbox) {
    return outbox.sendAll(async () => {
      const kept = await this.postComment(false, command => outbox.write(command, undefined, true));
      if (!kept && !this.uploading) this.problem = `Nothing was sent; your answer is still here. ${outbox.reason}`;
      return kept;
    });
  }

  async attach(files: File[]) {
    const { upload } = this.source();
    this.uploading = true; this.problem = ''; this.uploadTotal = files.length; this.uploadIndex = 0;
    try { for (const file of files) { this.uploadIndex += 1; if (this.images.length >= 8) throw new Error('An answer can include up to eight images.'); const image = await upload(file); this.images = [...this.images, image]; } }
    catch (e) { this.problem = e instanceof Error ? e.message : String(e); }
    finally { this.uploading = false; this.uploadTotal = 0; this.uploadIndex = 0; }
  }

  paste = (e: ClipboardEvent) => { const files = [...(e.clipboardData?.files ?? [])].filter(f => f.type.startsWith('image/')); if (files.length) { e.preventDefault(); void this.attach(files); } };
}

export class DecisionDock {
  constructor(readonly outbox: () => Outbox, private readonly inUse: () => boolean) {}
  open = $state.raw<DecisionAnswer[]>([]);
  model = $state.raw<DecisionAnswer>();
  aside = $state.raw<DecisionAnswer>();
  closed = $state.raw<DecisionAnswer>();

  enter(model: DecisionAnswer) {
    this.open = [...this.open, model];
    if (this.model && this.inUse()) return;
    this.model = model;
    this.closed = undefined;
  }

  leave(model: DecisionAnswer) {
    this.open = this.open.filter(other => other !== model);
    if (this.model !== model) return;
    this.model = this.open.at(-1);
    this.closed = !this.model && !model.closing && this.aside !== model && this.inUse() ? model : undefined;
  }
}
export const decisionDock = () => getContext<DecisionDock | undefined>(DecisionDock);
