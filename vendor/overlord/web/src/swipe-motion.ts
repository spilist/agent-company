import { prefersReducedMotion } from './dom-guards';

export function visibleFraction(offset: number, width: number): number {
  return width > 0 ? Math.max(0, Math.min(1, 1 - Math.abs(offset) / width)) : 0;
}
/** Adjacent faces share a cube center half a page behind the front surface. */
export function cubeTransform(offset: number, width: number, reducedMotion = false): string {
  if (reducedMotion || width <= 0) return `translate3d(${offset}px,0,0)`;
  const angle = Math.max(-1, Math.min(1, offset / width)) * 90;
  return `translateZ(${-width / 2}px) rotateY(${angle}deg) translateZ(${width / 2}px)`;
}

/** CSS ease-out (0,0,.58,1), shared by the outgoing face's WAAPI frames. */
export function cubeEase(t: number): number {
  if (t <= 0 || t >= 1) return Math.max(0, Math.min(1, t));
  let low = 0,
    high = 1;
  for (let i = 0; i < 18; i++) {
    const s = (low + high) / 2,
      x = 3 * (1 - s) * s * s * 0.58 + s * s * s;
    if (x < t) low = s;
    else high = s;
  }
  const s = (low + high) / 2;
  return 3 * (1 - s) * s * s + s * s * s;
}

export function clippedFraction(
  ...[left, right, viewportLeft, viewportRight, width]: [
    left: number,
    right: number,
    viewportLeft: number,
    viewportRight: number,
    width: number,
  ]
): number {
  return width > 0
    ? Math.min(1, Math.max(0, Math.min(right, viewportRight) - Math.max(left, viewportLeft)) / width)
    : 0;
}

/** Defocus each face according to its center's distance behind the front plane. */
export function cubeBlur(offset: number, width: number, reducedMotion = false): number {
  if (reducedMotion || width <= 0) return 0;
  const angle = (Math.min(1, Math.abs(offset) / width) * Math.PI) / 2;
  const depth = (width / 2) * (1 - Math.cos(angle));
  return Math.min(3, depth / 90);
}

interface SlideReveal {
  ready: () => boolean;
  selected: () => boolean;
  reveal: (value: number) => void;
  arrived: () => void;
}

export function revealSlide(node: HTMLElement, { ready, selected, reveal, arrived }: SlideReveal): () => void {
  let frame = 0;
  let start: number | null = null;
  let progress = 0;
  const step = (): void => {
    const time = performance.now();
    const rect = node.getBoundingClientRect();
    const viewport = node.parentElement?.getBoundingClientRect() ?? rect;
    const fraction = clippedFraction(rect.left, rect.right, viewport.left, viewport.right, node.clientWidth);
    if (ready()) {
      start ??= time;
      const t = prefersReducedMotion() ? 1 : Math.min(1, (time - start) / 300);
      progress = 1 - (1 - t) ** 3;
      reveal(progress);
    }
    if (selected() && fraction >= 0.999 && progress >= 1) {
      arrived();
      return;
    }
    frame = requestAnimationFrame(step);
  };
  frame = requestAnimationFrame(step);
  return () => cancelAnimationFrame(frame);
}
