// The look of every page: themes and the one chosen per area.

import { ExtensionsApi, type PackageTarget, partPath } from './extensions';
import type { Schemas } from './schemas';

/** The look of every page: the theme of the display and of the interface
 * as the UI applies it (`null`: the standard, also when the theme chosen
 * is gone or has a problem), the choice as stored (`chosen`) and the
 * revision of the look, which `status.appearance.revision` carries too. */
export type Appearance = Schemas['Appearance'];
/** The theme chosen per area as stored; `null`: the standard. */
export type ChosenThemes = Schemas['ChosenThemes'];
/** A theme as the UI applies it: colours per colour scheme, fonts and
 * images with the addresses of their files (`?v=` changes with each
 * file). The standard sets nothing. */
export type Theme = Schemas['Theme'];
export type ThemeFont = Schemas['ThemeFont'];
/** A theme in the list: the standard, built-in ones and uploaded ones,
 * these with their `problem` if they cannot be used. */
export type ThemeSummary = Schemas['ThemeSummary'];
/** A theme to make: its name, maybe the id of a theme to copy. */
export type NewTheme = Schemas['NewTheme'];
/** What a theme's name and values become (everything but its files);
 * a `Theme` read is taken as it is. */
export type ThemeChange = Schemas['ThemeChange'];
export type ThemeFontChange = Schemas['ThemeFontChange'];
export type ThemeFontStyle = Schemas['ThemeFontStyle'];

/** A theme's font slots. */
export type ThemeFontSlot = 'text' | 'numbers' | 'headings';

/** A place for a file in a theme: a logo or background per colour
 * scheme, or the `n`th file (from 0) of a font. */
export type ThemeSlot =
  | 'logo-light'
  | 'logo-dark'
  | 'background-light'
  | 'background-dark'
  | `font-${ThemeFontSlot}-${number}`;

/** What comes with a font file: the font's family (needed while the font
 * has none), the file's weight (`400`, `100 900`) and style. */
export interface ThemeFontUpload {
  family?: string;
  weight?: string;
  style?: ThemeFontStyle;
}

export class ThemesApi extends ExtensionsApi {
  /** The look of every page (anyone). */
  appearance(): Promise<Appearance> {
    return this.request('GET', '/api/appearance');
  }

  /** The themes to choose from (anyone). */
  themes(): Promise<ThemeSummary[]> {
    return this.request('GET', '/api/themes');
  }

  /** The theme `id` as the UI applies it (anyone); `unknown_theme` if
   * there is none, `theme_unusable` if it has a problem. */
  theme(id: string): Promise<Theme> {
    return this.request('GET', `/api/themes/${partPath(id)}`);
  }

  /** Makes a theme named `name` (administrators), empty or as a copy of
   * the theme `copyOf` with its values and files (`standard` gives an
   * empty one), in the package `target` says (a new one named as the theme
   * without it); its id comes from the name. */
  createTheme(name: string, copyOf?: string | null, target?: PackageTarget): Promise<Theme> {
    const body: NewTheme = {
      name,
      ...(copyOf ? { copy_of: copyOf } : {}),
      ...(target ? { package: target } : {}),
    };
    return this.request('POST', '/api/themes', body);
  }

  /** Changes the name, colours, fonts and background fit of the theme `id`
   * (administrators); `theme_invalid` with `details.field` for a value
   * against the rules, `builtin_theme` for a built-in one. */
  updateTheme(id: string, change: ThemeChange): Promise<Theme> {
    return this.request('PUT', `/api/themes/${partPath(id)}`, change satisfies ThemeChange);
  }

  /** Puts `file` into the place `slot` of the theme `id` (administrators):
   * an image for a logo or background, a font for a font's file, with
   * what comes with it in `font`. */
  putThemeFile(
    id: string,
    slot: ThemeSlot,
    file: Blob,
    font: ThemeFontUpload = {},
  ): Promise<Theme> {
    const query = new URLSearchParams();
    for (const key of ['family', 'weight', 'style'] as const) {
      const value = font[key];
      if (value !== undefined) query.set(key, value);
    }
    const search = query.toString() === '' ? '' : `?${query.toString()}`;
    return this.send(
      'PUT',
      `/api/themes/${partPath(id)}/files/${encodeURIComponent(slot)}${search}`,
      {
        headers: { 'Content-Type': file.type || 'application/octet-stream' },
        body: file,
      },
    );
  }

  /** Takes the file out of the place `slot` of the theme `id`
   * (administrators). */
  deleteThemeFile(id: string, slot: ThemeSlot): Promise<Theme> {
    return this.request('DELETE', `/api/themes/${partPath(id)}/files/${encodeURIComponent(slot)}`);
  }

  /** Chooses the theme of each area (administrators); `null` or
   * `standard` for the standard. */
  setAppearance(chosen: ChosenThemes): Promise<Appearance> {
    return this.request('PUT', '/api/settings/appearance', chosen satisfies ChosenThemes);
  }
}
