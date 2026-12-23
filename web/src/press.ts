const MOST = 1000, CLICK = 100;

export class Press {
  private hold?: PromiseWithResolvers<void>;
  private lifted?: ReturnType<typeof setTimeout>;
  private pointer?: number;
  constructor(private ended: () => void) {}
  get down() { return !!this.hold; }

  private end = () => {
    clearTimeout(this.lifted);
    this.lifted = undefined;
    this.hold?.resolve();
    this.hold = undefined;
    this.ended();
  };

  watch(signal: AbortSignal) {
    const options = { signal, capture: true };
    const clicked = new MessageChannel();
    clicked.port1.onmessage = () => { if (this.lifted) this.end(); };
    addEventListener('pointerdown', event => {
      if (!event.isPrimary) return;
      this.pointer = event.pointerId;
      clearTimeout(this.lifted);
      this.lifted = undefined;
      const next = Promise.withResolvers<void>();
      this.hold?.resolve(next.promise);
      this.hold = next;
      setTimeout(next.resolve, MOST);
    }, options);
    for (const lift of ['pointerup', 'pointercancel', 'pointermove'] as const) addEventListener(lift, event => { if (event.pointerId === this.pointer && this.hold && !event.buttons) this.lifted ??= setTimeout(this.end, CLICK); }, options);
    document.addEventListener('visibilitychange', () => { if (this.hold) this.end(); }, options);
    addEventListener('click', () => clicked.port2.postMessage(0), options);
    const native = window.fetch.bind(window);
    window.fetch = (...call) => native(...call).then(async answer => { await answer.clone().arrayBuffer(); return answer; }).finally(() => this.hold?.promise);
  }
}
