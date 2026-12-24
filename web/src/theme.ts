/** The colour mode of the page: the device's setting until a person chooses one, kept in this browser only. */
export type Theme = 'system' | 'light' | 'dark';

const KEY = 'ac.theme';
let unkept: Theme | undefined;
export const themeKept = () => !unkept;

export function storedTheme(): Theme {
  if (unkept) return unkept;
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

export function chooseTheme(theme: Theme): void {
  try {
    if (theme === 'system') localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, theme);
    unkept = undefined;
  } catch {
    unkept = theme;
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
