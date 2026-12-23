const MOST = 1000, CLICK = 100;

export class Press {
  private hold?: { over: Promise<void>; free: () => void };
  private limit?: ReturnType<typeof setTimeout>;
  private lifted?: ReturnType<typeof setTimeout>;
  constructor(private ended: () => void) {}
  get down() { return !!this.hold; }

  private end = () => {
    clearTimeout(this.limit);
    clearTimeout(this.lifted);
    this.lifted = undefined;
    this.hold?.free();
    this.hold = undefined;
    this.ended();
  };

  watch(signal: AbortSignal) {
    const options = { signal, capture: true };
    const clicked = new MessageChannel();
    clicked.port1.onmessage = () => { if (this.lifted) this.end(); };
    addEventListener('pointerdown', event => {
      if (!event.isPrimary) return;
      clearTimeout(this.lifted);
      this.lifted = undefined;
      if (this.hold) return;
      let free = () => {};
      this.hold = { over: new Promise(go => { free = go; }), free };
      this.limit = setTimeout(this.end, MOST);
    }, options);
    for (const lift of ['pointerup', 'pointercancel'] as const) addEventListener(lift, event => { if (event.isPrimary && this.hold) this.lifted = setTimeout(this.end, CLICK); }, options);
    addEventListener('click', () => clicked.port2.postMessage(0), options);
    const native = window.fetch.bind(window);
    window.fetch = (...call) => native(...call).then(async answer => { await answer.clone().arrayBuffer(); return answer; }).finally(() => this.hold?.over);
  }
}
