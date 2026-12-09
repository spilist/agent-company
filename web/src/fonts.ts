/** Overlord's Inconsolata, loaded by its URL from the page overlord serves; the board keeps no font file.
    When overlord does not answer, or does not allow this origin, the page keeps the device's monospace face of --mono. */
const FACES: [string, string][] = [['400', 'Regular'], ['700', 'Bold']];

export function loadOverlordFonts(overlord: string): void {
  if (typeof FontFace === 'undefined') return;
  for (const [weight, file] of FACES) {
    const face = new FontFace('Inconsolata Nerd Font Mono', `url(${overlord}/vendor/inconsolata-3.5.1/${file}.woff2) format('woff2')`, { weight, display: 'swap' });
    face.load().then((loaded) => document.fonts.add(loaded)).catch(() => {});
  }
}
