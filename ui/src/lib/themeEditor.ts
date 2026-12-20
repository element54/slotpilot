// The theme editor (ThemeEditor.svelte): a theme as a draft of four
// described forms (the colours in light and in dark, the fonts, the
// images), the draft as a theme for the preview with its new files at
// `blob:` addresses, going back to the base, saving (the theme made first
// for a new one or a copy, then its files, then its values: a font's
// family needs its file there first), where a refusal or a problem shows,
// and the active track's logo taken as the theme's. See
// docs/development/ui.md, "The theme editor".

import { limits } from './limits';
import {
  ApiError,
  apiErrorText,
  type Api,
  type PackageTarget,
  type Theme,
  type ThemeChange,
  type ThemeFont,
  type ThemeFontChange,
  type ThemeFontSlot,
  type ThemeFontUpload,
  type ThemeSlot,
} from './api';
import {
  isColor,
  isFamily,
  isKnownFamily,
  themeProblems,
  type Reason,
} from './appearance/validate';
import { trackLogoUrl } from './certificates';
import { baseValue, designValue, type DesignValue } from './designValues';
import {
  IMAGE_ACCEPT,
  THEME_IMAGE_BYTES,
  allFields,
  defaultValues,
  designValueForm,
  formValues,
  shownFile,
  textInEveryLanguage,
  type DescribedField,
  type DescribedGroup,
  type FileValue,
  type FontValue,
  type FormDescription,
  type FormValues,
  type Text,
} from './form/described';
import { reasonOnlyText } from './extensions';
import type { MessageKey, Translate } from './i18n';
import type { ColorScheme } from './theme';

/** The tabs of the editor. */
export type EditorTab = 'light' | 'dark' | 'fonts' | 'images';

export const editorTabs: readonly EditorTab[] = ['light', 'dark', 'fonts', 'images'];

/** The places of a theme's images, each a field of the images tab. */
export const IMAGE_SLOTS = [
  'logo-light',
  'logo-dark',
  'background-light',
  'background-dark',
] as const satisfies readonly ThemeSlot[];

export type ImageSlot = (typeof IMAGE_SLOTS)[number];

/** The field of how the background image fills the page. */
export const FIT_KEY = 'background-fit';

const FONT_SLOTS: readonly ThemeFontSlot[] = ['text', 'numbers', 'headings'];

/** A theme as it is edited: its name and the values of each tab's form
 * (`formValues`): colours by design value, fonts by their value
 * (`font-text`), images by their slot (`logo-light`) and the fit. */
export interface ThemeDraft {
  name: string;
  light: FormValues;
  dark: FormValues;
  fonts: FormValues;
  images: FormValues;
}

/** A field of the editor: its tab (`null`: the name above the tabs) and
 * its key in that tab's form. */
export interface FieldPlace {
  tab: EditorTab | null;
  key: string;
}

/** The longest name of a theme. */
export const MAX_NAME = limits.extension_name_chars;

const valueLabel = (value: DesignValue): Text =>
  textInEveryLanguage(`themes.editor.value.${value.name}` as MessageKey);

const groupLabel = (group: string): Text =>
  textInEveryLanguage(`themes.editor.group.${group}` as MessageKey);

/** A base font stack as a placeholder shows it, without its quotes. */
const fontStack = (stack: string) => stack.replace(/['"]/g, '');

/** The fonts' fields; a font whose base differs between the areas names
 * both. */
function fontsDescription(): FormDescription {
  return designValueForm({ scheme: 'light', kinds: ['font'], label: valueLabel, groupLabel }).map(
    (entry) =>
      entry.type !== 'group'
        ? entry
        : {
            ...entry,
            fields: entry.fields.map((field) => {
              const value = designValue(field.key);
              if (value === undefined) return field;
              const display = baseValue(value, 'display', 'light');
              const other = baseValue(value, 'interface', 'light');
              if (display === null || other === null || display === other) return field;
              const placeholder = textInEveryLanguage('themes.editor.font_base', {
                display: fontStack(display),
                interface: fontStack(other),
              });
              return { ...field, placeholder };
            }),
          },
  );
}

/** An image field of a theme. */
function imageField(key: ImageSlot, placeholder: MessageKey): DescribedField {
  return {
    key,
    type: 'image',
    label: textInEveryLanguage(`themes.editor.image.${key}` as MessageKey),
    placeholder: textInEveryLanguage(placeholder),
    accept: IMAGE_ACCEPT,
    max_bytes: THEME_IMAGE_BYTES,
  };
}

/** The images: the logo and the background per colour scheme, and how
 * the background fills the page. */
function imagesDescription(): FormDescription {
  const logo: DescribedGroup = {
    type: 'group',
    key: 'logo',
    label: groupLabel('logo'),
    help: textInEveryLanguage('themes.editor.logo_help'),
    fields: [
      imageField('logo-light', 'themes.editor.logo_none'),
      imageField('logo-dark', 'themes.editor.as_light'),
    ],
  };
  const background: DescribedGroup = {
    type: 'group',
    key: 'background',
    label: groupLabel('background'),
    help: textInEveryLanguage('themes.editor.background_help'),
    fields: [
      imageField('background-light', 'form.image_none'),
      imageField('background-dark', 'themes.editor.as_light'),
      {
        key: FIT_KEY,
        type: 'choice',
        label: textInEveryLanguage('themes.editor.fit'),
        default: 'cover',
        options: (['cover', 'contain', 'tile'] as const).map((fit) => ({
          value: fit,
          label: textInEveryLanguage(`themes.editor.fit.${fit}`),
        })),
      },
    ],
  };
  return [logo, background];
}

/** The form of each tab. */
export function editorDescriptions(): Record<EditorTab, FormDescription> {
  const colors = (scheme: ColorScheme) =>
    designValueForm({ scheme, kinds: ['color'], label: valueLabel, groupLabel });
  return {
    light: colors('light'),
    dark: colors('dark'),
    fonts: fontsDescription(),
    images: imagesDescription(),
  };
}

const descriptions = editorDescriptions();

/** The fonts' values as a form takes them: a family, or a family with the
 * address of its first file. */
function givenFonts(fonts: Record<string, ThemeFont>): Record<string, unknown> {
  const given: Record<string, unknown> = {};
  for (const slot of FONT_SLOTS) {
    const font = fonts[slot];
    if (font === undefined) continue;
    given[`font-${slot}`] =
      font.files.length === 0 ? font.family : { family: font.family, file: font.files[0].url };
  }
  return given;
}

/** The draft of `theme` (`null`: a new, empty one) named `name`. */
export function draftFrom(theme: Theme | null, name: string): ThemeDraft {
  return {
    name,
    light: formValues(descriptions.light, theme?.light ?? {}),
    dark: formValues(descriptions.dark, theme?.dark ?? {}),
    fonts: formValues(descriptions.fonts, givenFonts(theme?.fonts ?? {})),
    images: formValues(descriptions.images, {
      'logo-light': theme?.logo.light,
      'logo-dark': theme?.logo.dark,
      'background-light': theme?.background.light,
      'background-dark': theme?.background.dark,
      [FIT_KEY]: theme?.background.fit ?? 'cover',
    }),
  };
}

/** The name of a copy of the theme named `name`. */
export function copyName(t: Translate, name: string): string {
  return t('themes.editor.copy_name', { name });
}

/** The colours set, by design value. */
function colorsOf(values: FormValues): Record<string, string> {
  const colors: Record<string, string> = {};
  for (const [name, value] of Object.entries(values)) {
    if (typeof value === 'string' && value !== '') colors[name] = value;
  }
  return colors;
}

const fontOf = (draft: ThemeDraft, slot: ThemeFontSlot) =>
  draft.fonts[`font-${slot}`] as FontValue | null | undefined;

const fileOf = (draft: ThemeDraft, slot: ImageSlot) => draft.images[slot] as FileValue;

const fitOf = (draft: ThemeDraft) => draft.images[FIT_KEY] as 'cover' | 'contain' | 'tile';

/** Whether a font's file is one chosen now, not yet saved. */
const isNewFile = (font: FontValue) => font.file?.change.kind === 'new';

/**
 * The draft as a change of the theme's name and values (`PUT
 * /api/themes/{id}`), sent after its files: a font left empty goes back to
 * the base, a bundled or generic family has no files, a new own file is
 * the font's one file, described anew, and a font whose file is kept
 * keeps its files as they are.
 */
export function themeChange(draft: ThemeDraft): ThemeChange {
  const fonts: Record<string, ThemeFontChange> = {};
  for (const slot of FONT_SLOTS) {
    const font = fontOf(draft, slot);
    if (font === null || font === undefined) continue;
    if (font.file === null) fonts[slot] = { family: font.family, files: [] };
    else if (isNewFile(font)) fonts[slot] = { family: font.family, files: [{}] };
    else fonts[slot] = { family: font.family };
  }
  return {
    name: draft.name.trim(),
    light: colorsOf(draft.light),
    dark: colorsOf(draft.dark),
    fonts,
    background: { fit: fitOf(draft) },
  };
}

/** A file to put into its slot or to take out of it. */
export type FileStep =
  | { kind: 'put'; slot: ThemeSlot; file: Blob; font?: ThemeFontUpload }
  | { kind: 'delete'; slot: ThemeSlot };

/** What saving does with the files, in order: the images chosen or
 * removed (removing one never saved sends nothing), then a new file of
 * each font as its first, with its family. */
export function fileSteps(draft: ThemeDraft): FileStep[] {
  const steps: FileStep[] = [];
  for (const slot of IMAGE_SLOTS) {
    const { saved, change } = fileOf(draft, slot);
    if (change.kind === 'new') steps.push({ kind: 'put', slot, file: change.image });
    else if (change.kind === 'remove' && saved !== null) steps.push({ kind: 'delete', slot });
  }
  for (const slot of FONT_SLOTS) {
    const font = fontOf(draft, slot);
    if (!font?.file || font.file.change.kind !== 'new') continue;
    steps.push({
      kind: 'put',
      slot: `font-${slot}-0`,
      file: font.file.change.image,
      font: { family: font.family },
    });
  }
  return steps;
}

/** The theme saving writes: an existing one (`editing`), else a new one,
 * maybe a copy of `copyOf` with its values and files, in the package
 * `package` says (a new one named as the theme without it). */
export interface SaveTarget {
  editing: string | null;
  copyOf: string | null;
  package?: PackageTarget;
}

type ThemeCalls = Pick<Api, 'createTheme' | 'updateTheme' | 'putThemeFile' | 'deleteThemeFile'>;

/**
 * Saves `draft`: makes the theme first if it is new (`created` gets its
 * id at once, so that saving again after a refusal changes it), then puts
 * and deletes its files, then sends its name and values. A refusal stops
 * it there and is thrown.
 */
export async function saveTheme(
  api: ThemeCalls,
  target: SaveTarget,
  draft: ThemeDraft,
  created: (id: string) => void = () => {},
): Promise<Theme> {
  let id = target.editing;
  if (id === null) {
    id = (await api.createTheme(draft.name.trim(), target.copyOf, target.package)).id;
    created(id);
  }
  for (const step of fileSteps(draft)) {
    if (step.kind === 'put') await api.putThemeFile(id, step.slot, step.file, step.font);
    else await api.deleteThemeFile(id, step.slot);
  }
  return api.updateTheme(id, themeChange(draft));
}

/** The images of the draft as the preview shows them. */
function imagesOf(draft: ThemeDraft, light: ImageSlot, dark: ImageSlot) {
  return { light: shownFile(fileOf(draft, light)), dark: shownFile(fileOf(draft, dark)) };
}

/**
 * The draft as a theme for the preview (PreviewFrame.svelte): what it
 * holds now, new files at their `blob:` addresses, a font whose file is
 * kept with all the files of `source` (the theme loaded). What is being
 * typed and is no value yet (a colour, a family) is left out, so that the
 * preview keeps showing the rest.
 */
export function draftTheme(draft: ThemeDraft, source: Theme | null, id = 'draft'): Theme {
  const colors = (values: FormValues) =>
    Object.fromEntries(Object.entries(colorsOf(values)).filter(([, color]) => isColor(color)));
  const fonts: Record<string, ThemeFont> = {};
  for (const slot of FONT_SLOTS) {
    const font = fontOf(draft, slot);
    if (!font || !isFamily(font.family)) continue;
    if (font.file === null) {
      if (isKnownFamily(font.family)) fonts[slot] = { family: font.family, files: [] };
      continue;
    }
    if (font.file.change.kind === 'new') {
      const url = font.file.change.url;
      fonts[slot] = { family: font.family, files: [{ url, weight: null, style: null }] };
      continue;
    }
    const kept = source?.fonts[slot]?.files ?? [];
    if (shownFile(font.file) !== null && kept.length > 0) {
      fonts[slot] = { family: font.family, files: kept };
    }
  }
  return {
    id,
    name: draft.name,
    version: null,
    builtin: false,
    light: colors(draft.light),
    dark: colors(draft.dark),
    fonts,
    logo: imagesOf(draft, 'logo-light', 'logo-dark'),
    background: { ...imagesOf(draft, 'background-light', 'background-dark'), fit: fitOf(draft) },
  };
}

/** The `blob:` addresses of the files chosen in the draft, which the
 * editor releases once it closes. */
export function draftUrls(draft: ThemeDraft): string[] {
  const files: (FileValue | null | undefined)[] = [
    ...IMAGE_SLOTS.map((slot) => fileOf(draft, slot)),
    ...FONT_SLOTS.map((slot) => fontOf(draft, slot)?.file),
  ];
  return files.flatMap((file) => (file?.change.kind === 'new' ? [file.change.url] : []));
}

/** A tab's values back at the base: no colour or font set, every image
 * removed (a stored one is deleted once saved), the background filling
 * the page. */
export function baseValuesOf(tab: EditorTab, values: FormValues): FormValues {
  const base = defaultValues(descriptions[tab]);
  if (tab !== 'images') return base;
  for (const slot of IMAGE_SLOTS) {
    const { saved } = values[slot] as FileValue;
    base[slot] = { saved, change: saved === null ? { kind: 'keep' } : { kind: 'remove' } };
  }
  return base;
}

/** The field the service or the rules name (`dark.accent`,
 * `fonts.text.family`, `logo.light`, `name`); `null` for none of the
 * editor's. */
export function fieldPlace(field: string | undefined): FieldPlace | null {
  if (field === undefined) return null;
  if (field === 'name') return { tab: null, key: 'name' };
  const color = /^(light|dark)\.([a-z0-9-]+)$/.exec(field);
  if (color) {
    const tab = color[1] as ColorScheme;
    return allFields(descriptions[tab]).some((each) => each.key === color[2])
      ? { tab, key: color[2] }
      : null;
  }
  const font = /^fonts\.(text|numbers|headings)(?:[.[].*)?$/.exec(field);
  if (font) return { tab: 'fonts', key: `font-${font[1]}` };
  const image = /^(logo|background)\.(light|dark|fit)$/.exec(field);
  if (image) {
    if (image[2] === 'fit')
      return image[1] === 'background' ? { tab: 'images', key: FIT_KEY } : null;
    return { tab: 'images', key: `${image[1]}-${image[2]}` };
  }
  return null;
}

/** A refusal shown at its field: `theme_invalid` with a `field` of the
 * editor, its text the reason's (the code's for a reason this UI does not
 * know); `null` for any other refusal. */
export function refusalPlace(error: unknown, t: Translate): (FieldPlace & { text: string }) | null {
  if (!(error instanceof ApiError) || error.code !== 'theme_invalid') return null;
  const place = fieldPlace(error.details.field);
  if (place === null) return null;
  return { ...place, text: reasonOnlyText(t, error.details.reason) ?? apiErrorText(error, t) };
}

/** A problem the editor finds before saving, at its field. */
export interface DraftProblem extends FieldPlace {
  reason: Reason;
}

/** The draft's fonts as a manifest gives them, for the rules. */
function manifestFonts(draft: ThemeDraft): Record<string, unknown> {
  const fonts: Record<string, unknown> = {};
  for (const slot of FONT_SLOTS) {
    const font = fontOf(draft, slot);
    if (font === null || font === undefined) continue;
    fonts[slot] =
      font.file === null
        ? { family: font.family }
        : { family: font.family, files: [{ file: 'fonts/font.woff2' }] };
  }
  return fonts;
}

/** What keeps the draft from being saved by the rules a theme keeps
 * (`themeProblems`, as the service checks them), each at its field: the
 * name (1 to 60 characters), colours in hex, families. */
export function draftProblems(draft: ThemeDraft): DraftProblem[] {
  const problems: DraftProblem[] = [];
  const name = draft.name.trim();
  if (name === '' || [...name].length > MAX_NAME) {
    problems.push({ tab: null, key: 'name', reason: 'bad_manifest' });
  }
  const change = themeChange(draft);
  const theme = { light: change.light, dark: change.dark, fonts: manifestFonts(draft) };
  for (const problem of themeProblems(theme)) {
    const place = fieldPlace(problem.field);
    if (place !== null) problems.push({ ...place, reason: problem.reason });
  }
  return problems;
}

/** Where the logo of the active track profile is loaded from; `null`
 * while it has none (or no profile is known), so the editor offers no
 * button to take it. */
export function trackLogoOffer(track: { id: string; logo: string | null } | null): string | null {
  return track === null || track.logo === null ? null : trackLogoUrl(track.id);
}

/**
 * The track's logo (from `url`, `trackLogoOffer`) as the draft of an image
 * field holding `value`: a new file, which saving puts into the field's
 * slot. Fails when the logo cannot be loaded.
 */
export async function trackLogoDraft(
  url: string,
  value: FileValue,
  fetcher: (url: string, init: RequestInit) => Promise<Response> = fetch,
  objectUrl: (blob: Blob) => string = (blob) => URL.createObjectURL(blob),
): Promise<FileValue> {
  const response = await fetcher(url, { credentials: 'same-origin' });
  if (!response.ok) throw new ApiError(response.status === 404 ? 'not_found' : 'internal');
  const image = await response.blob();
  return { saved: value.saved, change: { kind: 'new', image, url: objectUrl(image) } };
}
