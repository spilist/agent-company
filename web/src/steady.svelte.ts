const HOLD = 500, LOOK = 100, SLACK = 8, CUE = 2500;

export class SteadyChoices {
  early = $state(0);
  private places: number[] = [];
  private seen = '';
  private since = 0;
  private pressed?: string;
  private focused = '';
  private keyed = false;
  private row?: HTMLElement;
  private cue?: ReturnType<typeof setTimeout>;
  private readonly identity: () => string;
  constructor(identity: () => string) { this.identity = identity; }

  private look() {
    const now = performance.now(), seen = this.row && !document.hidden ? this.identity() : '';
    const places = seen ? [...this.row!.querySelectorAll('button')].flatMap(button => { const { x, y } = button.getBoundingClientRect(); return [x, y]; }) : [];
    if (seen !== this.seen || places.length !== this.places.length || places.some((at, index) => Math.abs(at - this.places[index]!) > SLACK)) {
      this.seen = seen; this.places = places; this.since = now;
    }
    return !!seen && now - this.since >= HOLD;
  }
  private name(option: string) { return `${this.identity()} ${option}`; }
  watch = (row: HTMLElement) => {
    this.row = row;
    this.look();
    const look = () => { this.look(); }, timer = setInterval(look, LOOK);
    document.addEventListener('visibilitychange', look);
    document.addEventListener('scroll', look, true);
    return () => { clearInterval(timer); clearTimeout(this.cue); document.removeEventListener('visibilitychange', look); document.removeEventListener('scroll', look, true); this.row = undefined; this.seen = ''; };
  };
  restart() { this.seen = ''; this.pressed = this.pressed && ''; this.look(); }
  focus(option: string) { this.focused = this.name(option); }
  key(event: KeyboardEvent) { this.pressed = undefined; this.keyed = event.key === 'Enter' || event.key === ' '; }
  down(option: string) { this.keyed = false; this.pressed = this.look() ? this.name(option) : ''; }
  cancel() { this.pressed = undefined; }
  chosen(option: string) {
    const { pressed, keyed } = this, still = this.look();
    this.pressed = undefined; this.keyed = false;
    const chosen = keyed ? this.focused === this.name(option) : pressed === undefined ? still : pressed === this.name(option);
    clearTimeout(this.cue);
    this.early = chosen ? 0 : this.early + 1;
    if (!chosen) this.cue = setTimeout(() => { this.early = 0; }, CUE);
    return chosen;
  }
}
