const HOLD = 500, LOOK = 100;

export class SteadyChoices {
  still = $state(false);
  private place = '';
  private since = 0;
  private pressed = '';
  private row?: HTMLElement;
  private readonly identity: () => string;
  constructor(identity: () => string) { this.identity = identity; }

  private look() {
    const box = this.row?.getBoundingClientRect(), now = performance.now();
    const place = box && !document.hidden ? [this.identity(), this.row!.scrollTop, box.x, box.y, box.width, box.height].join(' ') : '';
    if (place !== this.place) { this.place = place; this.since = now; }
    return this.still = !!place && now - this.since >= HOLD;
  }
  watch = (row: HTMLElement) => {
    this.row = row;
    this.look();
    const look = () => { this.look(); }, timer = setInterval(look, LOOK);
    document.addEventListener('visibilitychange', look);
    document.addEventListener('scroll', look, true);
    return () => { clearInterval(timer); document.removeEventListener('visibilitychange', look); document.removeEventListener('scroll', look, true); this.row = undefined; this.place = ''; this.still = false; };
  };
  restart() { this.place = this.pressed = ''; this.still = false; }
  down(option: string) { this.pressed = this.look() ? `${this.identity()} ${option}` : ''; }
  chosen(event: MouseEvent, option: string) {
    const pressed = this.pressed;
    this.pressed = '';
    return event.detail ? pressed === `${this.identity()} ${option}` : this.look();
  }
}
