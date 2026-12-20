// The look of every page: themes and the one chosen per area.

import { type PackageTarget, partPath } from './extensions';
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
