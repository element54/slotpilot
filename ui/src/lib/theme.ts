export type Theme = 'light' | 'dark';

/** The theme to start with: the saved choice if valid, else the system's. */
export function initialTheme(saved: string | null, prefersDark: boolean): Theme {
  if (saved === 'light' || saved === 'dark') return saved;
  return prefersDark ? 'dark' : 'light';
}
