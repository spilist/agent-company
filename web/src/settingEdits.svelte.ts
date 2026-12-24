import type { First, Workspace } from './workspace.ts';

type Seat = { enabled: boolean; skip: string[]; version: number };
type Failure = { text: string; unsure: boolean; expected?: number };

export class SettingEdits {
  saving = $state<Record<string, boolean>>({});
  opened = $state<Record<string, boolean>>({});
  removed = $state<string[]>([]);
  wanted = $state<number>();
  private failures = $state<Record<string, Failure>>({});
  private mine = $state.raw<Seat>();
  private kept = $state.raw<{ before: number; limit: number }>();
  private turn: Promise<unknown> = Promise.resolve();
  private timer?: ReturnType<typeof setTimeout>;

  constructor(private actor: string, private read: () => First | Workspace | null, private unsure: () => boolean, private send: (command: Record<string, unknown>) => Promise<string>, private closed: (text: string) => void) {}

  get seat(): Seat | undefined {
    const read = this.read()?.seat;
    return this.mine && this.mine.version > (read?.version ?? 0) ? this.mine : read;
  }
  private get stored() {
    const data = this.read(), stalled = data?.home?.stalled;
    return stalled ? { limit: stalled.wip_limit, open: stalled.wip_open } : data && 'wip' in data ? { limit: data.wip.max_open_goals, open: data.wip.open_goals } : undefined;
  }
  get goals() {
    const read = this.stored;
    return read && this.kept?.before === read.limit ? { ...read, limit: this.kept.limit } : read;
  }
  seen() {
    const read = this.stored;
    if (this.kept && read && read.limit !== this.kept.before) this.kept = undefined;
  }
  private unread = (failure: Failure) => failure.expected !== undefined && failure.expected === this.seat?.version;
  get rereading() { return Object.values(this.failures).some(this.unread); }
  failed(id: string): string {
    const failure = this.failures[id];
    if (!failure) return '';
    if (failure.unsure) return this.unsure() ? 'No answer came, so this may not be saved. Retry above.' : '';
    if (failure.expected === undefined) return `Not saved: ${failure.text}`;
    return `Not saved: it was changed somewhere else first. ${this.unread(failure) ? 'Reading the value now…' : 'This is the value now.'}`;
  }

  private async save(id: string, value: boolean, what: string, act: () => Promise<Omit<Failure, 'unsure'> | undefined>) {
    delete this.failures[id];
    this.saving[id] = value;
    const done: ReturnType<typeof act> = this.turn.then(() => this.read()?.actor === this.actor ? act() : { text: 'Another account is connected.' });
    this.turn = done;
    const failure = await done;
    delete this.saving[id];
    if (!failure) return;
    this.failures[id] = { ...failure, unsure: this.unsure() };
    if (!this.unsure()) this.closed(`Settings: ${what} was not saved. ${failure.expected === undefined ? failure.text : 'It was changed somewhere else first.'}`);
  }
  saveSeat(id: string, value: boolean, what: string, edit: (seat: Seat) => Partial<Seat>) {
    void this.save(id, value, what, async () => {
      const { enabled, skip, version: expected } = this.seat!, next = { enabled, skip, ...edit({ enabled, skip, version: expected }) };
      const text = await this.send({ operation: 'seat_loop', ...next, reason: `Settings: ${what}`, expected });
      if (text) return { text, expected: text.includes('changed since') ? expected : undefined };
      this.mine = { ...next, version: expected + 1 };
    });
  }
  step(by: number) {
    this.wanted = (this.wanted ?? this.goals!.limit) + by;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.saveLimit(), 700);
  }
  private saveLimit() {
    clearTimeout(this.timer);
    const limit = this.wanted, before = this.stored?.limit;
    if (limit === this.goals?.limit) this.wanted = undefined;
    if (this.wanted === undefined || limit === undefined || before === undefined || 'limit' in this.saving) return;
    void this.save('limit', true, `goal limit ${limit}`, async () => {
      const text = await this.send({ operation: 'wip', limit, reason: `Settings: goal limit ${limit}` });
      if (!text) this.kept = { before, limit };
      this.wanted = undefined;
      return text ? { text } : undefined;
    });
  }
  close() {
    this.saveLimit();
    this.removed = [];
    for (const id of Object.keys(this.failures)) if (!this.unread(this.failures[id]!)) delete this.failures[id];
  }
}
