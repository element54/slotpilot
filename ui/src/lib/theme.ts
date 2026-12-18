/** Light or dark: the colour scheme a page is shown in. */
export type ColorScheme = 'light' | 'dark';

/** The colour scheme to start with: the saved choice if valid, else the
 * system's. */
export function initialScheme(saved: string | null, prefersDark: boolean): ColorScheme {
  if (saved === 'light' || saved === 'dark') return saved;
  return prefersDark ? 'dark' : 'light';
}
