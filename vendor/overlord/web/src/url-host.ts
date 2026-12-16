// Where the host of a URL written out as text ends. src/file_state/url_host.rs reads
// recent links with the same code point lists and rules, and tests/bare-urls.json
// holds the cases both must agree on. Pure, so it can be unit tested.

type CodeRange = readonly [number, number];
const inRanges = (cp: number, ranges: readonly CodeRange[]): boolean => ranges.some(([a, b]) => a <= cp && cp <= b);
/** Characters beyond ASCII that are never part of a host: all but letters, decimal
 *  digits and marks, so punctuation ("।", "،"), symbols, spaces, superscripts and
 *  circled forms ("example.com¹", "㉠") end it. Hex ranges, the same text as in
 *  src/file_state/url_host.rs; tests/links.test.ts derives it from Unicode. */
const NOT_HOST_TEXT = [
  '80-a9 ab-b4 b6-b9 bb-bf d7 f7 2c2-2c5 2d2-2df 2e5-2eb 2ed 2ef-2ff 375 37e 384-385 387 3f6 482',
  '55a-55f 589-58f 5be 5c0 5c3 5c6 5f3-60f 61b-61f 66a-66d 6d4 6dd-6de 6e9 6fd-6fe 700-70f 7f6-7f9',
  '7fe-7ff 830-83e 85e 888 890-891 8e2 964-965 970 9f2-9fb 9fd a76 af0-af1 b70 b72-b77 bf0-bfa',
  'c77-c7f c84 d4f d58-d5e d70-d79 df4 e3f e4f e5a-e5b f01-f17 f1a-f1f f2a-f34 f36 f38 f3a-f3d f85',
  'fbe-fc5 fc7-fda 104a-104f 109e-109f 10fb 1360-137c 1390-1399 1400 166d-166e 1680 169b-169c',
  '16eb-16f0 1735-1736 17d4-17d6 17d8-17db 17f0-180a 180e 1940-1945 19da-19ff 1a1e-1a1f 1aa0-1aa6',
  '1aa8-1aad 1b4e-1b4f 1b5a-1b6a 1b74-1b7f 1bfc-1bff 1c3b-1c3f 1c7e-1c7f 1cc0-1cc7 1cd3 1fbd',
  '1fbf-1fc1 1fcd-1fcf 1fdd-1fdf 1fed-1fef 1ffd-2070 2074-207e 2080-208e 20a0-20c1 2100-2101',
  '2103-2106 2108-2109 2114 2116-2118 211e-2123 2125 2127 2129 212e 213a-213b 2140-2144 214a-214d',
  '214f-2182 2185-2bff 2ce5-2cea 2cf9-2cff 2d70 2e00-2e2e 2e30-3004 3007-3029 3030 3036-303a',
  '303d-303f 309b-309c 30a0 30fb 3190-319f 31c0-31ef 3200-33ff 4dc0-4dff a490-a4c6 a4fe-a4ff',
  'a60d-a60f a673 a67e a6e6-a6ef a6f2-a716 a720-a721 a789-a78a a828-a82b a830-a839 a874-a877',
  'a8ce-a8cf a8f8-a8fa a8fc a92e-a92f a95f a9c1-a9cd a9de-a9df aa5c-aa5f aa77-aa79 aade-aadf',
  'aaf0-aaf1 ab5b ab6a-ab6b abeb d800-f8ff fb29 fbb2-fbd2 fd3e-fd4f fd90-fd91 fdc8-fdcf fdfc-fdff',
  'fe10-fe19 fe30-fe6b feff-ff0f ff1a-ff20 ff3b-ff40 ff5b-ff65 ffe0-fffd 10100-101fc 102e1-102fb',
  '10320-10323 10341 1034a 1039f 103d0-103d5 1056f 10857-1085f 10877-1087f 108a7-108af 108fb-108ff',
  '10916-1091f 1093f 109bc-109bd 109c0-109ff 10a40-10a58 10a7d-10a7f 10a9d-10a9f 10ac8 10aeb-10af6',
  '10b39-10b3f 10b58-10b5f 10b78-10b7f 10b99-10baf 10cfa-10cff 10d6e 10d8e-10e7e 10ead 10ed0-10ed8',
  '10f1d-10f26 10f51-10f59 10f86-10f89 10fc5-10fcb 11047-11065 110bb-110c1 110cd 11140-11143',
  '11174-11175 111c5-111c8 111cd 111db 111dd-111f4 11238-1123d 112a9 113d4-113d8 1144b-1144f',
  '1145a-1145d 114c6 115c1-115d7 11641-11643 11660-1166c 116b9 1173a-1173f 1183b 118ea-118f2',
  '11944-11946 119e2 11a3f-11a46 11a9a-11a9c 11a9e-11aa2 11b00-11b09 11be1 11c41-11c45 11c5a-11c71',
  '11ef7-11ef8 11f43-11f4f 11fc0-11fff 12400-12474 12ff1-12ff2 13430-1343f 16a6e-16a6f 16af5',
  '16b37-16b3f 16b44-16b45 16b5b-16b61 16d6d-16d6f 16e80-16e9a 16fe2 16ff4-16ff6 1bc9c 1bc9f-1ccef',
  '1ccfa-1cef0 1cf50-1d164 1d16a-1d16c 1d173-1d17a 1d183-1d184 1d18c-1d1a9 1d1ae-1d241 1d245-1d378',
  '1d6c1 1d6db 1d6fb 1d715 1d735 1d74f 1d76f 1d789 1d7a9 1d7c3 1d800-1d9ff 1da37-1da3a 1da6d-1da74',
  '1da76-1da83 1da85-1da8b 1e14f 1e2ff 1e5ff 1e8c7-1e8cf 1e95e-1ed3d 1eef0-1fbef 1fbfa e0001-e007f',
  'f0000-10fffd',
].join(' ');
const NOT_HOST: readonly CodeRange[] = NOT_HOST_TEXT.split(' ').map((token) => {
  const [from, to = from] = token.split('-').map((hex) => Number.parseInt(hex, 16));
  return [from!, to!] as const;
});
/** Hangul, Han, kana, Thai, Lao, Myanmar and Khmer, written without spaces: a
 *  particle or the next word can follow a host directly ("example.com에서",
 *  "example.comで", "example.comครับ"). */
const UNSPACED: readonly CodeRange[] = [
  [0x0e00, 0x0eff],
  [0x1000, 0x109f],
  [0x1100, 0x11ff],
  [0x1780, 0x17ff],
  [0x2e80, 0x2fdf],
  [0x3005, 0x3007],
  [0x3021, 0x3029],
  [0x3031, 0x3035],
  [0x3038, 0x303c],
  [0x3041, 0x30ff],
  [0x3131, 0x318e],
  [0x31f0, 0x31ff],
  [0x3400, 0x4dbf],
  [0x4e00, 0x9fff],
  [0xa960, 0xa97f],
  [0xac00, 0xd7ff],
  [0xf900, 0xfaff],
  [0xff66, 0xffdc],
  [0x20000, 0x3ffff],
];
/** What URL parsing reads as a dot, and joiners and invisible characters it keeps
 *  inside or drops from a label: a host cut there would be a different host. */
const HOST_JOINERS = [
  0xad, 0x200b, 0x200c, 0x200d, 0x2060, 0x2061, 0x2062, 0x2063, 0x2064, 0x206a, 0x206b, 0x206c, 0x206d, 0x206e, 0x206f,
  0x3002, 0xfeff, 0xff0e, 0xff61,
];

/** Whether `cp` lies in one of the sorted, disjoint `ranges`. */
function inSorted(cp: number, ranges: readonly CodeRange[]): boolean {
  let low = 0,
    high = ranges.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (ranges[mid]![1] < cp) low = mid + 1;
    else high = mid;
  }
  return low < ranges.length && ranges[low]![0] <= cp;
}
const isHostChar = (cp: number): boolean =>
  cp < 0x80 ? /[A-Za-z0-9._-]/.test(String.fromCharCode(cp)) : !inSorted(cp, NOT_HOST);
const isUnspaced = (cp: number): boolean => inRanges(cp, UNSPACED);
const isLabelChar = (cp: number): boolean => isHostChar(cp) && cp !== 0x2d && cp !== 0x2e && cp !== 0x5f;
function hasUnspaced(text: string): boolean {
  for (const ch of text) if (isUnspaced(ch.codePointAt(0)!)) return true;
  return false;
}

/** "user@host" and "token:secret@host": the host is not where the text starts. */
function startsWithUserinfo(rest: string): boolean {
  for (const ch of rest) {
    if (ch === '@') return true;
    if (ch !== ':' && !isHostChar(ch.codePointAt(0)!)) return false;
  }
  return false;
}
/** The host characters at the start of `rest`, each with its UTF-16 offset. */
function hostRun(rest: string): { chars: { at: number; cp: number }[]; end: number } {
  const chars: { at: number; cp: number }[] = [];
  let end = 0;
  for (const ch of rest) {
    const cp = ch.codePointAt(0)!;
    if (!isHostChar(cp)) break;
    chars.push({ at: end, cp });
    end += ch.length;
  }
  return { chars, end };
}
function stopsInsideHost(rest: string, end: number): boolean {
  const stop = rest.codePointAt(end);
  if (stop === undefined || !HOST_JOINERS.includes(stop)) return false;
  const after = rest.codePointAt(end + String.fromCodePoint(stop).length);
  return after !== undefined && isHostChar(after);
}
/** An unspaced script straight after another script's letter or digit, in the
 *  last label, is the sentence going on: the host ends there (`cut`). In an
 *  earlier label ("abc한국.kr") it may be part of the host when that script runs to
 *  the dot (`mixed`); when other letters follow it ("example.com에서v2.json") the
 *  end is unknown: null. */
function particleStart(
  rest: string,
  run: { chars: { at: number; cp: number }[]; end: number },
): { end: number; cut: boolean; mixed: boolean } | null {
  let mixed = false;
  for (let k = 1; k < run.chars.length; k++) {
    const { at, cp } = run.chars[k]!,
      prev = run.chars[k - 1]!.cp;
    if (!isUnspaced(cp) || isUnspaced(prev) || !isLabelChar(prev)) continue;
    const tail = rest.slice(at, run.end);
    if (!/\.[^.]/.test(tail)) return { end: at, cut: true, mixed };
    if (!onlyUnspaced(tail.slice(0, tail.indexOf('.')))) return null;
    mixed = true;
  }
  return { end: run.end, cut: false, mixed };
}
function onlyUnspaced(text: string): boolean {
  for (const ch of text) if (!isUnspaced(ch.codePointAt(0)!)) return false;
  return true;
}
/** A path or port after the host: "?", "#" or a bare ":" may close the sentence. */
const pathOrPortAt = (rest: string, end: number): boolean => rest[end] === '/' || /^:\d/.test(rest.slice(end));
function portEnd(rest: string, end: number): number {
  const port = /^:\d+/.exec(rest.slice(end));
  return port ? end + port[0].length : end;
}

/** The length of the host and port at the start of `rest`, or null when no host
 *  can be told apart from the text around it: a link to a different host is worse
 *  than none. */
function authorityEnd(rest: string): number | null {
  if (rest.startsWith('[')) {
    const ipv6 = /^\[[0-9a-fA-F:]+\]/.exec(rest);
    return ipv6 ? portEnd(rest, ipv6[0].length) : null;
  }
  if (startsWithUserinfo(rest)) return null;
  const run = hostRun(rest),
    host = particleStart(rest, run);
  if (!host?.end || (!host.cut && stopsInsideHost(rest, run.end))) return null;
  // A last label in an unspaced script ("도메인.한국에서") or such a script inside
  // an earlier label gives no sign of where the sentence starts, unless a path or
  // port follows the host.
  const name = rest.slice(0, host.end).replace(/\.+$/, '');
  if ((host.mixed || hasUnspaced(name.slice(name.lastIndexOf('.') + 1))) && !pathOrPortAt(rest, host.end)) return null;
  return portEnd(rest, host.end);
}

const URL_START = /https?:\/\//giu;
/** How far text that starts like an address but names no host reaches: to a
 *  space, a quote, bracket or comma, or punctuation beyond ASCII ("，", "。"), so
 *  that no address or path inside it is offered and a later one still is. */
function rejectedLength(rest: string): number {
  let end = 0;
  for (const ch of rest) {
    const cp = ch.codePointAt(0)!;
    if (/[\s"'`<>(),]/u.test(ch) || (cp >= 0x80 && inSorted(cp, NOT_HOST))) break;
    end += ch.length;
  }
  return end;
}
const URL_PATH = /[/?#][\p{L}\p{N}\p{M}\-._~:/?#[\]@!$&'()*+,;=%]*/uy;

/** The http(s) addresses written out in `text`, before the sentence's
 *  punctuation is trimmed. `url` is null where the text starts like an address
 *  but names no host that can be told apart; `end` then says how far it reaches. */
export function bareUrls(text: string): { index: number; url: string | null; end: number }[] {
  const found: { index: number; url: string | null; end: number }[] = [];
  let consumed = 0;
  for (const start of text.matchAll(URL_START)) {
    if (start.index < consumed) continue;
    const from = start.index + start[0].length,
      auth = authorityEnd(text.slice(from));
    if (auth === null) {
      consumed = from + rejectedLength(text.slice(from));
      found.push({ index: start.index, url: null, end: consumed });
      continue;
    }
    URL_PATH.lastIndex = from + auth;
    consumed = URL_PATH.test(text) ? URL_PATH.lastIndex : from + auth;
    found.push({ index: start.index, url: text.slice(start.index, consumed), end: consumed });
  }
  return found;
}
