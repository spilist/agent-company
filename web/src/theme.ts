/** The colour mode of the page: the device's setting until a person chooses one, kept in this browser only. */
export type Theme = 'system' | 'light' | 'dark';

const KEY = 'ac.theme';
const ORDER: Theme[] = ['system', 'light', 'dark'];

export function storedTheme(): Theme {
  try {
    const value = localStorage.getItem(KEY);
    return value === 'light' || value === 'dark' ? value : 'system';
  } catch {
    return 'system';
  }
}

export function applyTheme(theme: Theme): void {
  if (theme === 'system') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', theme);
}

export function nextTheme(theme: Theme): Theme {
  return ORDER[(ORDER.indexOf(theme) + 1) % ORDER.length];
}

export function chooseTheme(theme: Theme): void {
  try {
    if (theme === 'system') localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, theme);
  } catch {
    /* The choice then lasts until the page is closed. */
  }
  applyTheme(theme);
}

const OVERLORD = 'ac.overlord';

/** The address of overlord's pages, kept when the board page last saw it, so the specimen page can link to overlord's. */
export function rememberOverlord(address: string): void {
  try { localStorage.setItem(OVERLORD, address); } catch { /* The specimen page then shows no link. */ }
}

export function rememberedOverlord(): string {
  try { return localStorage.getItem(OVERLORD) ?? ''; } catch { return ''; }
}
