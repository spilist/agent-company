import { getContext } from 'svelte';
import type AnswerInput from './AnswerInput.svelte';
import { attachments, type ImageRef, type Listing, type Question, type Submit } from './workspace.ts';

type Source = { question: Question; data: Listing; send: Submit; disabled: boolean; upload: (file: File) => Promise<ImageRef> };

export class DecisionAnswer {
  answer = $state('');
  composing = $state('');
  draft = $state('');
  images = $state<ImageRef[]>([]);
  uploading = $state(false);
  uploadTotal = $state(0);
  uploadIndex = $state(0);
  problem = $state('');
  loaded = $state(false);
  input = $state<AnswerInput>();
  keyboard = $state(false);
  constructor(private readonly source: () => Source) {}

  get question() { return this.source().question; }
  get disabled() { return this.source().disabled; }
  get unsent() { return !!this.answer.trim() || !!this.composing || this.images.length > 0; }
  get cannotPost() { return this.disabled || this.uploading || !this.unsent; }

  async respond(body: string) {
    const { question, data, send } = this.source();
    this.problem = '';
    if (await send({ operation: 'answer', thread: question.thread, question: question.id, basis: question.response_basis, body, ...attachments(this.images) })) {
      if (this.answer === body) { this.answer = ''; this.draft = ''; localStorage.setItem(`ac.answer.${question.id}`, ''); }
      this.images = [];
    } else {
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

  async postComment(opinionOnly: boolean) {
    const { question, send } = this.source();
    this.problem = '';
    this.input?.flush();
    const submitted = this.answer;
    const attached = this.images;
    const opinion = submitted.trim();
    if (!opinion && !attached.length) return;
    if (await send({ operation: 'comment', ...(opinionOnly ? { opinion_only: true } : {}), thread: question.thread, body: opinion, ...attachments(attached) })) {
      if (this.answer === submitted && !this.composing) {
        this.input?.hide();
        this.answer = ''; this.draft = ''; localStorage.setItem(`ac.answer.${question.id}`, '');
      }
      this.images = this.images.filter(image => !attached.includes(image));
    }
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
  model = $state.raw<DecisionAnswer>();
  /** The open decision that waits while the person writes to Message. */
  aside = $state.raw<DecisionAnswer>();
}
export const decisionDock = () => getContext<DecisionDock | undefined>(DecisionDock);
