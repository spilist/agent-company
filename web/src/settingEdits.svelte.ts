export const EARLIER = 'an earlier change or message from this browser is not confirmed. Retry it above, then change this again.';
export class SettingEdits {
  opened = $state<Record<string, boolean>>({});
  removed = $state<string[]>([]);
  saving = $state.raw<{ id: string; value: boolean | number; sent?: boolean }>();
  private failure = $state.raw<{ id: string; text: string; unsure: boolean }>();

  constructor(private fresh: () => boolean, private unsure: () => boolean, private send: (command: Record<string, unknown>) => Promise<string>, private closed: (text: string) => void) {}

  get busy() { return !!this.saving || !this.fresh(); }
  failed(id: string): string {
    if (this.failure?.id !== id) return '';
    const { text, unsure } = this.failure, moved = text.includes('changed since');
    if (unsure && this.unsure()) return 'No answer came, so this may not be saved. Retry above.';
    if (unsure) return this.fresh() ? '' : 'Reading the value now…';
    return `Not saved: ${moved ? 'it was changed somewhere else first.' : text}${this.fresh() ? moved ? ' This is the value now.' : '' : ' Reading the value now…'}`;
  }
  async save(id: string, value: boolean | number, what: string, command: Record<string, unknown>) {
    if (this.busy) return;
    this.failure = undefined;
    this.saving = { id, value };
    const text = await this.send({ ...command, reason: `Settings: ${what}` });
    this.saving = text ? undefined : { id, value, sent: true };
    if (!text) return;
    this.failure = { id, text, unsure: text !== EARLIER && this.unsure() };
    if (!this.failure.unsure) this.closed(`Settings: ${what} was not saved. ${text}`);
  }
  landed() { if (this.saving?.sent && this.fresh()) this.saving = undefined; }
  close() {
    this.removed = [];
    if (this.fresh()) this.failure = undefined;
  }
}
