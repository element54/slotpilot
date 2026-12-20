// The certificate design editor (CertificateEditor.svelte, the page in
// CertificateCanvas.svelte): a design as a draft (its name, the design as
// the service gives it with files as paths in the package, the saved
// files' addresses and the files chosen since at `blob:` addresses), the
// files chosen put at paths of their own, the fields added, ordered and
// removed, their frames moved and resized on the page in mm, sample data
// to show, saving (the design made first for a new one or a copy, then
// its new files, then the design; the files it put deleted again when
// that fails) and where a refusal shows. See docs/development/ui.md, "The
// certificate design editor".

import {
  ApiError,
  apiErrorText,
  type Api,
  type CertificateDesignChange,
  type CertificateDesignDetail,
  type CertificateField,
  type CertificateFieldKind,
  type CertificateFont,
  type CertificateLayout,
  type CertificatePage,
  type CertificateTextStyle,
  type CertificateTexts,
  type EveningDetail,
  type PackageTarget,
  type ResultEntry,
  type SeriesDetail,
} from './api';
import { statsOf, seriesCertificatesOf, type Certificate } from './certificates';
import { eveningCertificatesOf, sectionTitle } from './evening';
import { bundledFonts } from './bundledFonts';
import { contrastRatio, MIN_CONTRAST } from './contrast';
import { reasonOnlyText } from './extensions';
import {
  GENERIC_FONT_FAMILIES,
  IMAGE_ACCEPT,
  THEME_IMAGE_BYTES,
  type DescribedField,
  type DescribedGroup,
} from './form/described';
import { formatDate, formatNumber } from './format';
import {
  HANDLES,
  arrowStep,
  frameAt,
  frameOf as frameBetween,
  handleAt,
  handleCursor,
  handlePoint,
  movedEdges,
  pickAt,
  resizedEdges,
  type Edges,
  type Frame,
  type Handle,
  type Point,
  type Room,
} from './frameGeometry';
import type { Reason } from './appearance/validate';
import {
  MAX_FIELDS,
  MAX_TEXT_CHARS,
  MAX_TEXT_SIZE,
  MIN_FIELD_EDGE,
  MIN_TEXT_SIZE,
  certificateProblems,
  fieldKeys,
  defaultMinSize,
  isTextKind,
  pageSize,
} from './certificateDesign/validate';
import type { Language, MessageKey, Translate } from './i18n';
import { filesMade, withPaths } from './packageFiles';
import { resultTitle } from './results';

/** The longest name of a design. */
export const MAX_NAME = 60;

/** A file chosen in the editor and not saved yet. */
export interface AddedFile {
  file: Blob;
  /** Its `blob:` address, which the editor owns. */
  url: string;
}

/** A certificate design as it is edited. */
export interface CertificateDraft {
  name: string;
  /** The design, files named by their paths in the package. */
  design: CertificateLayout;
  /** Where the saved files are served, by path (the detail's `files`). */
  saved: Record<string, string>;
  /** The files chosen since, by the path saving puts them at. */
  added: Record<string, AddedFile>;
  /** The paths of the files its package's other parts name (the
   * detail's `other_files`), which a file chosen does not take. */
  others?: string[];
}

// ---- the draft ----

/** A deep copy of plain data (also of a Svelte state's). */
const copyOf = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

/** The draft of the design `detail` (as `GET /api/certificate-designs/{id}`
 * gives it) named `name`. */
export function draftFrom(detail: CertificateDesignDetail, name: string): CertificateDraft {
  return {
    name,
    design: copyOf(detail.design),
    saved: { ...detail.files },
    added: {},
    others: [...detail.other_files],
  };
}

const DEFAULT_FAMILY = 'Inter';
const SERIF = 'Noto Serif Display';

/** A text field's look, at the size `size` (pt). */
function textStyle(
  size: number,
  color = '#000000',
  family = DEFAULT_FAMILY,
  weight = 400,
): CertificateTextStyle {
  const min = defaultMinSize(size);
  return {
    font: { family, weight, style: 'normal' },
    size,
    min_size: min,
    wrap_size: min,
    color,
    align: 'center',
    valign: 'middle',
    line_height: 1.15,
    letter_spacing: 0,
    balance_spacing: true,
    uppercase: false,
  };
}

/** How a values block looks besides its text, every default filled in:
 * labels of `size` pt in `color` and `font`. */
function valuesLook(size: number, color: string, font: CertificateTextStyle['font']) {
  return {
    layout: 'row' as const,
    label_size: size,
    label_color: color,
    label_font: { ...font },
    label_letter_spacing: 0,
    label_uppercase: false,
    label_gap: 0.5,
    rule_color: color,
    rule_width: 0,
    divider_width: 0,
    padding: 0,
    label_above: false,
    cell_gap: 0,
    icon_size: 8,
  };
}

/** The design a new one starts on, as the service makes it: the logo, the
 * title `title`, event, place, name, drivers, car, values, location and
 * date, and the signature, on a portrait page. */
function starterLayout(title: string): CertificateLayout {
  const dark = '#1f2937';
  const grey = '#4b5563';
  const at = (x: number, y: number, width: number, height: number) => ({
    x,
    y,
    width,
    height,
    rotate: 0,
  });
  const style = (size: number, min: number, color: string, family = DEFAULT_FAMILY, weight = 400) =>
    ({
      ...textStyle(size, color, family, weight),
      min_size: min,
      wrap_size: min,
    }) satisfies CertificateTextStyle;
  const image = { fit: 'contain', align: 'center', valign: 'middle' } as const;
  return {
    page: 'portrait',
    paper: '#ffffff',
    fonts: [],
    fields: [
      { kind: 'logo', ...at(80, 15, 50, 25), ...image },
      { kind: 'text', text: title, ...at(15, 45, 180, 22), ...style(44, 24, dark, SERIF, 600) },
      { kind: 'event', ...at(15, 70, 180, 10), ...style(16, 9, grey) },
      {
        kind: 'place',
        ...at(55, 90, 100, 35),
        ...style(64, 32, dark, SERIF, 700),
        scale_by_digits: false,
        suffix: { scale: 1, color: dark, gap: 0 },
      },
      { kind: 'name', ...at(15, 135, 180, 20), ...style(32, 16, dark, SERIF, 600) },
      { kind: 'drivers', ...at(15, 157, 180, 9), ...style(13, 8, grey) },
      { kind: 'car', ...at(15, 168, 180, 9), ...style(13, 8, grey) },
      {
        kind: 'values',
        ...at(20, 190, 170, 25),
        ...style(16, 10, dark, DEFAULT_FAMILY, 600),
        ...valuesLook(9, grey, { family: DEFAULT_FAMILY, weight: 600, style: 'normal' }),
      },
      { kind: 'location', ...at(20, 240, 85, 8), ...style(11, 7, grey), align: 'left' },
      { kind: 'date', ...at(20, 249, 85, 8), ...style(11, 7, grey), align: 'left' },
      {
        kind: 'signature',
        text: '{signature}',
        ...at(120, 243, 70, 14),
        ...style(10, 7, grey),
        line_color: dark,
        line_width: 0.3,
      },
    ],
  };
}

/** The draft of a new design named `name`, on the starter layout. */
export function starterDraft(name: string, t: Translate): CertificateDraft {
  return { name, design: starterLayout(t('certificate.title')), saved: {}, added: {} };
}

/** The draft as the change saving sends, after its files. */
export function designChange(draft: CertificateDraft): CertificateDesignChange {
  return { name: draft.name.trim(), design: draft.design };
}

/** The paths of the files `design` names, each once: the background, the
 * logo, the fonts' files and the images of fields. */
export function namedPaths(design: CertificateLayout): string[] {
  const paths = [
    design.background?.file,
    design.logo,
    ...design.fonts.flatMap((font) => font.files.map((file) => file.file)),
    ...design.fields.flatMap((field) => {
      if (field.kind === 'image') return [field.file];
      if (field.kind === 'values') {
        return Object.values(field.per_value ?? {}).map((look) => look.icon);
      }
      return [];
    }),
  ];
  return [...new Set(paths.filter((path): path is string => path !== undefined && path !== ''))];
}

/** Where the file at `path` is loaded from: a file chosen at its `blob:`
 * address, a saved one at the service's; `null` for none. */
export function fileUrl(draft: CertificateDraft, path: string): string | null {
  return draft.added[path]?.url ?? draft.saved[path] ?? null;
}

/** The draft as a design to draw (OwnDesign.svelte): the design as it is
 * now, each file at the address `fileUrl` gives. */
export function draftDetail(draft: CertificateDraft, id = 'draft'): CertificateDesignDetail {
  const files = { ...draft.saved };
  for (const [path, added] of Object.entries(draft.added)) files[path] = added.url;
  return {
    id,
    name: draft.name,
    version: '',
    own: true,
    design: draft.design,
    files,
    other_files: [...(draft.others ?? [])],
  };
}

/** The `blob:` addresses of the files chosen in the draft, which the
 * editor releases once it closes. */
export function draftUrls(draft: CertificateDraft): string[] {
  return Object.values(draft.added).map((added) => added.url);
}

/** The draft without the files chosen that its design no longer names
 * (replaced or removed), and their `blob:` addresses to release; the same
 * draft when there are none. */
export function tidyFiles(draft: CertificateDraft): {
  draft: CertificateDraft;
  released: string[];
} {
  const named = new Set(namedPaths(draft.design));
  const kept: Record<string, AddedFile> = {};
  const released: string[] = [];
  for (const [path, added] of Object.entries(draft.added)) {
    if (named.has(path)) kept[path] = added;
    else released.push(added.url);
  }
  return released.length === 0
    ? { draft, released }
    : { draft: { ...draft, added: kept }, released };
}

// ---- files chosen ----

// The helpers that name a file chosen serve the layout editor too
// (layoutEditor.ts).

export type ObjectUrl = (file: Blob) => string;

export const objectUrlOf: ObjectUrl = (file) => URL.createObjectURL(file);

const IMAGE_EXTENSIONS = ['png', 'jpg', 'jpeg', 'webp', 'svg'];
const FONT_EXTENSIONS = ['woff2', 'woff', 'ttf', 'otf'];
const IMAGE_TYPES: Record<string, string> = {
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/webp': 'webp',
  'image/svg+xml': 'svg',
};

/** The name of a file picked, `null` for a blob without one. */
export const nameOf = (file: Blob) =>
  typeof File !== 'undefined' && file instanceof File ? file.name : null;

/** The extension a package takes `file` with, as an image or a font: its
 * name's, else (an image) its type's; `null` for a file of another kind. */
export function extensionOf(file: Blob, kind: 'image' | 'font'): string | null {
  const extension = /\.([^./]+)$/.exec(nameOf(file) ?? '')?.[1].toLowerCase();
  const allowed = kind === 'image' ? IMAGE_EXTENSIONS : FONT_EXTENSIONS;
  if (extension !== undefined && allowed.includes(extension)) return extension;
  return kind === 'image' ? (IMAGE_TYPES[file.type] ?? null) : null;
}

/** Names Windows takes for a device, not a file, which the service
 * refuses in a package. */
const WINDOWS_DEVICE = /^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])$/;

/** `text` as a part of a path: lower case, `-` between words, only
 * `a-z 0-9 _ -`; `fallback` when nothing is left, or a name Windows
 * keeps for a device. */
export function slug(text: string, fallback: string): string {
  const part = text
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 40)
    .replace(/-+$/, '');
  return part === '' || WINDOWS_DEVICE.test(part) ? fallback : part;
}

/** A path in `folder` that no file of the draft has, in any case:
 * `<stem>.<ext>`, else `<stem>-2.<ext>` and on; from `<stem>-<first>.<ext>`
 * on when `first` is given. */
function freePath(
  draft: CertificateDraft,
  folder: string,
  stem: string,
  extension: string,
  first?: number,
): string {
  const taken = new Set(
    [
      ...Object.keys(draft.saved),
      ...Object.keys(draft.added),
      ...namedPaths(draft.design),
      ...(draft.others ?? []),
    ].map((path) => path.toLowerCase()),
  );
  for (let n = first ?? 1; ; n++) {
    const name = n === 1 && first === undefined ? stem : `${stem}-${n}`;
    const path = `${folder}/${name}.${extension}`;
    if (!taken.has(path.toLowerCase())) return path;
  }
}

/** `draft` with `file` chosen to be saved at `path`. */
function withFile(
  draft: CertificateDraft,
  path: string,
  file: Blob,
  objectUrl: ObjectUrl,
): CertificateDraft {
  return { ...draft, added: { ...draft.added, [path]: { file, url: objectUrl(file) } } };
}

/** The draft with `image` as its background (`images/background.<ext>`),
 * or without one (`null`); unchanged for a file that is no image. */
export function setBackground(
  draft: CertificateDraft,
  image: Blob | null,
  objectUrl: ObjectUrl = objectUrlOf,
): CertificateDraft {
  if (image === null) {
    const { background: _, ...design } = draft.design;
    return { ...draft, design };
  }
  const extension = extensionOf(image, 'image');
  if (extension === null) return draft;
  const path = freePath(draft, 'images', 'background', extension);
  const next = withFile(draft, path, image, objectUrl);
  return { ...next, design: { ...draft.design, background: { file: path } } };
}

/** The draft with `image` as its own logo (`images/logo.<ext>`), or
 * without one (`null`); unchanged for a file that is no image. */
export function setLogo(
  draft: CertificateDraft,
  image: Blob | null,
  objectUrl: ObjectUrl = objectUrlOf,
): CertificateDraft {
  if (image === null) {
    const { logo: _, ...design } = draft.design;
    return { ...draft, design };
  }
  const extension = extensionOf(image, 'image');
  if (extension === null) return draft;
  const path = freePath(draft, 'images', 'logo', extension);
  return { ...withFile(draft, path, image, objectUrl), design: { ...draft.design, logo: path } };
}

/** The draft with `image` shown by its field `index` of the kind `image`
 * (`images/<name>.<ext>` after the file's name, else `images/image.<ext>`);
 * unchanged for another field or a file that is no image. */
export function setFieldImage(
  draft: CertificateDraft,
  index: number,
  image: Blob,
  objectUrl: ObjectUrl = objectUrlOf,
): CertificateDraft {
  const field = draft.design.fields[index];
  const extension = extensionOf(image, 'image');
  if (field?.kind !== 'image' || extension === null) return draft;
  const stem = slug((nameOf(image) ?? '').replace(/\.[^.]*$/, ''), 'image');
  const path = freePath(draft, 'images', stem, extension);
  const next = withFile(draft, path, image, objectUrl);
  return { ...next, design: replaceField(draft.design, index, { ...field, file: path }) };
}

/** The draft with `file` as one more file of its own font `family`
 * (`fonts/<family>-<n>.<ext>`), the family added when it is new;
 * unchanged for a file that is no font. */
export function addFontFile(
  draft: CertificateDraft,
  family: string,
  file: Blob,
  objectUrl: ObjectUrl = objectUrlOf,
  options: { weight?: string; style?: 'normal' | 'italic' } = {},
): CertificateDraft {
  const extension = extensionOf(file, 'font');
  if (extension === null) return draft;
  const fonts = draft.design.fonts;
  const known = fonts.find((font) => font.family === family);
  const path = freePath(
    draft,
    'fonts',
    slug(family, 'font'),
    extension,
    (known?.files.length ?? 0) + 1,
  );
  const entry: CertificateFont['files'][number] = { file: path, ...options };
  const next: CertificateFont[] =
    known === undefined
      ? [...fonts, { family, files: [entry] }]
      : fonts.map((font) => (font === known ? { ...font, files: [...font.files, entry] } : font));
  return { ...withFile(draft, path, file, objectUrl), design: { ...draft.design, fonts: next } };
}

/** The draft without the file `index` of its font `family`, and without
 * the family once it has no file left. */
export function removeFontFile(
  draft: CertificateDraft,
  family: string,
  index: number,
): CertificateDraft {
  const fonts = draft.design.fonts.flatMap((font) => {
    if (font.family !== family) return [font];
    const files = font.files.filter((_, at) => at !== index);
    return files.length === 0 ? [] : [{ ...font, files }];
  });
  return { ...draft, design: { ...draft.design, fonts } };
}

/** The draft without its own font `family`. */
export function removeFont(draft: CertificateDraft, family: string): CertificateDraft {
  const fonts = draft.design.fonts.filter((font) => font.family !== family);
  return { ...draft, design: { ...draft.design, fonts } };
}

// ---- fields ----

type ImageKind = 'logo' | 'driver_photo' | 'car_image' | 'image';
type ShapeKind = 'line' | 'box';

/** The size of a new field of each kind in mm, and of its text in pt. */
const NEW_FIELD: Record<CertificateFieldKind, { width: number; height: number; size?: number }> = {
  text: { width: 180, height: 15, size: 16 },
  place: { width: 80, height: 30, size: 48 },
  name: { width: 180, height: 20, size: 28 },
  drivers: { width: 180, height: 10, size: 14 },
  car: { width: 180, height: 10, size: 14 },
  run: { width: 180, height: 10, size: 14 },
  event: { width: 180, height: 10, size: 16 },
  location: { width: 85, height: 8, size: 11 },
  date: { width: 85, height: 8, size: 11 },
  signature: { width: 70, height: 14, size: 10 },
  values: { width: 170, height: 25, size: 14 },
  logo: { width: 50, height: 30 },
  driver_photo: { width: 40, height: 50 },
  car_image: { width: 60, height: 35 },
  image: { width: 50, height: 30 },
  line: { width: 170, height: 1 },
  box: { width: 20, height: 20 },
};

/** What a field of the kinds `text` and `image` needs besides: its text
 * (`Text` if not given) and the path of its image. */
export interface FieldExtra {
  text?: string;
  file?: string;
}

/** Where a field is: its frame, and whom it follows if it does. */
type Placing = Frame & { id?: string; follows?: { field?: string; gap: number }; rotate?: number };

/** Where `field` is, at `top` down the page when it follows another. */
const placingOf = (field: CertificateField, top = field.y ?? 0): Placing => {
  const { x, width, height, id, follows, rotate } = field;
  return {
    x,
    y: top,
    width,
    height,
    rotate,
    ...(id === undefined ? {} : { id }),
    ...(follows === undefined ? {} : { follows: { ...follows } }),
  };
};

/** A field's place as the field holds it: its `y`, or whom it follows. */
const placed = ({ y, follows, rotate, ...rest }: Placing) => {
  const turned = { ...rest, rotate: rotate ?? 0 };
  return follows === undefined ? { ...turned, y } : { ...turned, follows };
};

/** The look of a text field's text; `null` for an image or a shape. */
function styleOf(field: CertificateField): CertificateTextStyle | null {
  if (!isTextKind(field.kind) || !('font' in field)) return null;
  const {
    font,
    size,
    min_size,
    wrap_size,
    color,
    align,
    valign,
    line_height,
    letter_spacing,
    balance_spacing,
    uppercase,
    shadow,
    box,
  } = field;
  return {
    font: { ...font },
    size,
    min_size,
    wrap_size,
    color,
    align,
    valign,
    line_height,
    letter_spacing,
    balance_spacing,
    uppercase,
    ...(shadow === undefined ? {} : { shadow: { ...shadow } }),
    ...(box === undefined ? {} : { box: { ...box } }),
  };
}

/** A field of `kind` at `at`, its text in `style`. */
function fieldOf(
  kind: CertificateFieldKind,
  at: Placing,
  style: CertificateTextStyle,
  extra: FieldExtra,
): CertificateField {
  const frame = placed(at);
  if (kind === 'line' || kind === 'box') {
    const shape = { ...frame, color: style.color };
    return kind === 'line'
      ? { kind, ...shape, thickness: 0.3 }
      : {
          kind: kind as Exclude<ShapeKind, 'line'>,
          ...shape,
          border_color: style.color,
          border_width: 0,
          border_style: 'solid',
          radius: 0,
          skew: 0,
        };
  }
  if (!isTextKind(kind)) {
    const image = {
      ...frame,
      fit: 'contain' as const,
      align: 'center' as const,
      valign: 'middle' as const,
    };
    return kind === 'image'
      ? { kind, ...image, file: extra.file ?? '' }
      : { kind: kind as Exclude<ImageKind, 'image'>, ...image };
  }
  switch (kind) {
    case 'text':
      return { kind, ...frame, ...style, text: extra.text ?? 'Text' };
    case 'signature':
      return {
        kind,
        ...frame,
        ...style,
        text: '{signature}',
        line_color: style.color,
        line_width: 0.3,
      };
    case 'place':
      return {
        kind,
        ...frame,
        ...style,
        scale_by_digits: false,
        suffix: { scale: 1, color: style.color, gap: 0 },
      };
    case 'values':
      return {
        kind,
        ...frame,
        ...style,
        ...valuesLook(defaultMinSize(style.size), style.color, style.font),
      };
    default:
      return { kind: kind as 'name', ...frame, ...style };
  }
}

/** A new field of `kind` with the defaults of its kind, in the middle of
 * a `page` page. */
export function newField(
  kind: CertificateFieldKind,
  page: CertificatePage,
  extra: FieldExtra = {},
): CertificateField {
  const { width, height, size } = NEW_FIELD[kind];
  const pageMm = pageSize(page);
  const frame = { x: (pageMm.width - width) / 2, y: (pageMm.height - height) / 2, width, height };
  return fieldOf(kind, frame, textStyle(size ?? 16), extra);
}

/** `field` turned into a field of `kind` where it is: a text keeps how
 * it looks, everything else is the new kind's default. */
export function withKind(
  field: CertificateField,
  kind: CertificateFieldKind,
  extra: FieldExtra = {},
): CertificateField {
  if (field.kind === kind) return field;
  const style = styleOf(field) ?? textStyle(NEW_FIELD[kind].size ?? 16);
  return fieldOf(kind, placingOf(field), style, extra);
}

/** Whether `design` takes one more field. */
export const canAddField = (design: CertificateLayout) => design.fields.length < MAX_FIELDS;

/** `design` with `field` added on top of the others; unchanged when it has
 * as many as it may. */
export function addField(design: CertificateLayout, field: CertificateField): CertificateLayout {
  return canAddField(design) ? { ...design, fields: [...design.fields, field] } : design;
}

/** `design` with its field `index` replaced by `field`. */
export function replaceField(
  design: CertificateLayout,
  index: number,
  field: CertificateField,
): CertificateLayout {
  return { ...design, fields: design.fields.map((each, at) => (at === index ? field : each)) };
}

/** `design` without its field `index`. */
export function removeField(design: CertificateLayout, index: number): CertificateLayout {
  return { ...design, fields: design.fields.filter((_, at) => at !== index) };
}

/** `design` with its field `from` moved to `to` in the order (the last is
 * drawn on top); unchanged when either is not a field. */
export function moveField(design: CertificateLayout, from: number, to: number): CertificateLayout {
  const count = design.fields.length;
  if (from < 0 || from >= count || to < 0 || to >= count || from === to) return design;
  const fields = [...design.fields];
  const [field] = fields.splice(from, 1);
  fields.splice(to, 0, field);
  return { ...design, fields };
}

// ---- geometry ----

// Frames, handles and hits are those of every editor (frameGeometry.ts);
// here they are in mm on the page, moved and resized in tenths of a mm.
export { HANDLES, handleAt, handleCursor, handlePoint, pickAt };
export type { Frame, Handle, Point };

/** The index of the field drawn last whose frame holds `point` (its
 * edges too), `null` when none does. */
export const fieldAt: (fields: readonly Frame[], point: Point) => number | null = frameAt;

/** A length in mm as tenths of a mm, a whole number. */
const tenths = (mm: number) => Math.round(mm * 10);

/** A length in mm on the grid as tenths: whole mm, or a tenth when
 * `free`. */
const snapped = (mm: number, free: boolean) =>
  free ? tenths(mm) : Math.round(tenths(mm) / 10) * 10;

/** A frame in mm from its edges in tenths. */
const frameFromTenths = (edges: Edges): Frame => {
  const { x, y, width, height } = frameBetween(edges);
  return { x: x / 10, y: y / 10, width: width / 10, height: height / 10 };
};

/** The edges of `frame` in tenths. */
const tenthsOf = (frame: Frame): Edges => {
  const [left, top] = [tenths(frame.x), tenths(frame.y)];
  return { left, top, right: left + tenths(frame.width), bottom: top + tenths(frame.height) };
};

/** A `page` page in tenths, with the least edge of a field. */
const pageRoom = (page: CertificatePage): Room => {
  const { width, height } = pageSize(page);
  return { width: tenths(width), height: tenths(height), min: tenths(MIN_FIELD_EDGE) };
};

/** Pixels on the screen as mm at `scale` (pixels per mm). */
export const pxToMm = (px: number, scale: number) => px / scale;

/** mm as pixels on the screen at `scale` (pixels per mm). */
export const mmToPx = (mm: number, scale: number) => mm * scale;

/** `frame` moved by `dx`, `dy` mm, onto the 1 mm grid (`free`: to a
 * tenth), and kept on the page. */
export function moveFrame(
  frame: Frame,
  dx: number,
  dy: number,
  page: CertificatePage,
  free = false,
): Frame {
  const to = movedEdges(
    tenthsOf(frame),
    snapped(frame.x + dx, free),
    snapped(frame.y + dy, free),
    pageRoom(page),
  );
  return frameFromTenths(to);
}

/** `frame` resized at `handle` by `dx`, `dy` mm: the edges it moves onto
 * the 1 mm grid (`free`: to a tenth), at least 1 mm apart and on the
 * page; the other edges stay. */
export function resizeFrame(
  frame: Frame,
  handle: Handle,
  dx: number,
  dy: number,
  page: CertificatePage,
  free = false,
): Frame {
  const target: Edges = {
    left: snapped(frame.x + dx, free),
    top: snapped(frame.y + dy, free),
    right: snapped(frame.x + frame.width + dx, free),
    bottom: snapped(frame.y + frame.height + dy, free),
  };
  return frameFromTenths(resizedEdges(tenthsOf(frame), handle, target, pageRoom(page)));
}

/** `start` dragged by `dxPx`, `dyPx` pixels at `scale` (pixels per mm):
 * moved, or resized at a handle. */
export function dragFrame(
  start: Frame,
  handle: Handle | 'move',
  dxPx: number,
  dyPx: number,
  scale: number,
  page: CertificatePage,
  free: boolean,
): Frame {
  const [dx, dy] = [pxToMm(dxPx, scale), pxToMm(dyPx, scale)];
  return handle === 'move'
    ? moveFrame(start, dx, dy, page, free)
    : resizeFrame(start, handle, dx, dy, page, free);
}

/** `frame` moved by an arrow key `key`: 1 mm, 10 mm with Shift, kept on
 * the page; `null` for another key. */
export function nudgeFrame(
  frame: Frame,
  key: string,
  shift: boolean,
  page: CertificatePage,
): Frame | null {
  const arrow = arrowStep(key);
  if (arrow === null) return null;
  const step = shift ? 10 : 1;
  return moveFrame(frame, arrow[0] * step, arrow[1] * step, page, true);
}

/** The longest part of a text field's text its name shows. */
const LABEL_TEXT = 40;

/** A field's accessible name: its kind (a text field with the start of
 * its text), where it is and how large, in mm in `language`. */
export function frameLabel(field: CertificateField, t: Translate, language: Language): string {
  const name = fieldName(field, t);
  const mm = (value: number) => formatNumber(value, language, 1, { upTo: true, grouping: false });
  return t('certificate.canvas.field', {
    name,
    x: mm(field.x),
    y: mm(field.y ?? 0),
    width: mm(field.width),
    height: mm(field.height),
  });
}

/** A field's short name: its kind (`certificate.field.<kind>`), a text
 * field with the start of its text. */
export function fieldName(field: CertificateField, t: Translate): string {
  if (field.kind !== 'text') return t(`certificate.field.${field.kind}` as MessageKey);
  const text = String(field.text ?? '')
    .replace(/\s+/g, ' ')
    .trim();
  const shown =
    [...text].length > LABEL_TEXT ? `${[...text].slice(0, LABEL_TEXT).join('')}…` : text;
  return t('certificate.canvas.text_field', { text: shown });
}

/** `field` kept on a `page` page: no wider or higher than it, pushed
 * back onto it (a field following another keeps where it follows). */
function onPage(field: CertificateField, page: CertificatePage): CertificateField {
  const size = pageSize(page);
  const width = Math.min(field.width, size.width);
  const height = Math.min(field.height, size.height);
  const x = Math.min(field.x, (tenths(size.width) - tenths(width)) / 10);
  if (field.follows !== undefined) {
    const { y: _y, ...following } = field;
    return { ...following, x, width, height };
  }
  const y = Math.min(field.y ?? 0, (tenths(size.height) - tenths(height)) / 10);
  return { ...field, x, y, width, height };
}

/** `field` at `frame` (as the canvas has it, `top` its start down the
 * page): a field that follows another keeps following it, its gap
 * changed by as much as it moved down. */
export function framed(field: CertificateField, frame: Frame, top: number): CertificateField {
  const { x, width, height } = frame;
  if (field.follows === undefined) return { ...field, x, y: frame.y, width, height };
  const gap = Math.round((field.follows.gap + frame.y - top) * 10) / 10;
  const { y: _y, ...following } = field;
  return { ...following, x, width, height, follows: { ...field.follows, gap } };
}

/** `design` on a `page` page, its fields kept on it. */
export function withPage(design: CertificateLayout, page: CertificatePage): CertificateLayout {
  return { ...design, page, fields: design.fields.map((field) => onPage(field, page)) };
}

// ---- sample data ----

/** What the sample shows: a race, a series or an evening, a driver or a
 * team, a name of usual length or a long one. */
export interface SampleChoice {
  kind: 'race' | 'series' | 'evening';
  team: boolean;
  longName: boolean;
}

/** A certificate to show in the editor, as a design draws it. */
export interface CertificateSample {
  certificate: Certificate;
  texts: CertificateTexts;
  subtitle: string;
  photo: string | null;
  carImage: string | null;
}

/** A neutral picture as a `data:` address. */
const placeholder = (width: number, height: number, shape: string) =>
  `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}">` +
      `<rect width="${width}" height="${height}" fill="#e5e7eb"/>` +
      `<g fill="#9ca3af">${shape}</g></svg>`,
  )}`;

/** The driver's photo of the sample: a head and shoulders. */
export const SAMPLE_PHOTO = placeholder(
  80,
  100,
  '<circle cx="40" cy="38" r="18"/><path d="M8 100c0-22 14-36 32-36s32 14 32 36z"/>',
);

/** The car's image of the sample: a car from the side. */
export const SAMPLE_CAR_IMAGE = placeholder(
  120,
  70,
  '<path d="M10 46l8-12 22-6 30-2 22 8 16 6v8H10z"/>' +
    '<circle cx="32" cy="48" r="9"/><circle cx="92" cy="48" r="9"/>',
);

const SAMPLE_DRIVERS = ['Mia Wagner', 'Jonas Becker'];
const LONG_DRIVER = 'Maximiliane Alexandra von Hohenstein-Liebenfels';
const SAMPLE_TEAM = 'Red Comets';
const LONG_TEAM = 'The Remarkably Persistent Red Comets of the North';

/**
 * A certificate to show with the design: its values made by the same
 * functions as in print (`statsOf` of a race, `seriesCertificatesOf`,
 * `eveningCertificatesOf`), texts in the UI language, and neutral
 * pictures for the driver's photo (none for a team) and the car's image
 * (a race only).
 */
export function sampleCertificate(
  choice: SampleChoice,
  language: Language,
  t: Translate,
  today: Date = new Date(),
): CertificateSample {
  const { kind, team } = choice;
  const name = team
    ? choice.longName
      ? LONG_TEAM
      : SAMPLE_TEAM
    : choice.longName
      ? LONG_DRIVER
      : SAMPLE_DRIVERS[0];
  const texts: CertificateTexts = {
    event: t(`certificate.sample.${kind}`),
    location: t('certificate.sample.location'),
    date: formatDate(today, language, 'long'),
    signature: t('certificate.signature'),
  };
  const photo = team ? null : SAMPLE_PHOTO;
  let certificate: Certificate;
  let subtitle: string;
  if (kind === 'race') {
    // The values a race's entry has, of all an entry holds.
    const entry = { laps: 42, time_s: 312.456, best_lap_s: 6.789, lane: 2, heats: null };
    certificate = {
      index: 0,
      place: 1,
      name,
      drivers: team ? SAMPLE_DRIVERS : [],
      team,
      car: 'Blue Comet · 1:32',
      photoDriver: team ? null : 1,
      photoCar: 1,
      stats: statsOf(entry as ResultEntry, { kind: 'race' }, language),
    };
    subtitle = resultTitle({ kind: 'race', heat: null, mini: false }, t);
  } else if (kind === 'series') {
    const cell = (place: number | null, points: number | null) => ({
      place,
      points,
      disqualified: false,
      missed: points === null,
    });
    const detail = {
      series: { kind: team ? 'teams' : 'drivers' },
      table: {
        rows: [
          {
            place: 1,
            total: 87,
            competitor: { id: 1, name },
            cells: [cell(1, 25), cell(2, 18), cell(1, 25), cell(3, 19), cell(null, null)],
          },
        ],
      },
    };
    // Only what the certificates are made of.
    certificate = seriesCertificatesOf(
      detail as unknown as Pick<SeriesDetail, 'series' | 'table'>,
      language,
    )[0];
    subtitle = t('series.standings');
  } else {
    const detail = {
      overview: {
        pole_from: 0,
        rows: [
          {
            place: 1,
            disqualified: false,
            pole: true,
            fastest_lap: true,
            best_lap_s: 6.712,
            cells: [{ best_lap_s: 6.801 }],
            competitor: { name, team, driver: team ? null : 1 },
          },
        ],
      },
    };
    // Only what the certificates are made of.
    certificate = eveningCertificatesOf(
      detail as unknown as Pick<EveningDetail, 'overview'>,
      language,
    )[0];
    const final = { kind: 'race' as const, profile_name: t('certificate.sample.race') };
    subtitle = sectionTitle({ ...final, race_profile: '' }, 2, t);
  }
  return {
    certificate,
    texts,
    subtitle,
    photo,
    carImage: kind === 'race' ? SAMPLE_CAR_IMAGE : null,
  };
}

// ---- saving ----

/** A file saving puts, at its path in the package. */
export interface FileStep {
  path: string;
  file: Blob;
}

/** The files saving puts, in the order the design names them: those chosen
 * that it still names. Nothing is deleted: saving the design removes the
 * files it no longer names. */
export function fileSteps(draft: CertificateDraft): FileStep[] {
  return namedPaths(draft.design).flatMap((path) => {
    const added = draft.added[path];
    return added === undefined ? [] : [{ path, file: added.file }];
  });
}

/** The design saving writes: one of one's own (`editing`), else a new
 * one, maybe a copy of `copyOf` with its design and files (`copied`, the
 * design it had when the draft was made of it), in the package `package`
 * says (a new one named as the design without it). */
export interface SaveTarget {
  editing: string | null;
  copyOf: string | null;
  copied?: CertificateLayout;
  package?: PackageTarget;
}

/** The draft once its design was made as `made`: the files it names
 * where the service put them (a copy's files and the files chosen get
 * other names where the package has them already, `filesMade`), the
 * paths its package's other parts name. */
export function draftMade(
  draft: CertificateDraft,
  made: CertificateDesignDetail,
  copied: CertificateLayout | null,
): CertificateDraft {
  const files = filesMade(
    draft,
    made,
    copied === null ? null : namedPaths(copied),
    namedPaths(made.design),
  );
  return {
    name: draft.name,
    design: withPaths(draft.design, files.renames),
    saved: files.saved,
    added: files.added,
    others: files.others,
  };
}

/** The service's calls saving makes. */
export type CertificateDesignCalls = Pick<
  Api,
  | 'createCertificateDesign'
  | 'updateCertificateDesign'
  | 'putCertificateFile'
  | 'deleteCertificateFile'
>;

/**
 * Saves `draft`: makes the design first if it is new (in the package the
 * target says; `created` gets its id and the draft as it is now made,
 * `draftMade`, at once, so that saving again after a refusal changes it),
 * then puts its new files, then sends its name and design. A refusal stops
 * it there and is thrown, after the files put so far are deleted again
 * (the service keeps a file put but never named).
 */
export async function saveDesign(
  api: CertificateDesignCalls,
  target: SaveTarget,
  draft: CertificateDraft,
  created: (id: string, draft: CertificateDraft) => void = () => {},
): Promise<CertificateDesignDetail> {
  let id = target.editing;
  if (id === null) {
    const made = await api.createCertificateDesign(
      draft.name.trim(),
      target.copyOf,
      target.package,
    );
    id = made.id;
    draft = draftMade(draft, made, target.copyOf === null ? null : (target.copied ?? null));
    created(id, draft);
  }
  const change = designChange(draft);
  const put: string[] = [];
  try {
    for (const step of fileSteps(draft)) {
      await api.putCertificateFile(id, step.path, step.file);
      put.push(step.path);
    }
    return await api.updateCertificateDesign(id, change);
  } catch (error) {
    for (const path of put) {
      // What cannot be deleted stays unnamed; the refusal matters.
      await api.deleteCertificateFile(id, path).catch(() => {});
    }
    throw error;
  }
}

// ---- refusals ----

/** A value of the design as a whole. */
export type DesignValueKey = 'page' | 'paper' | 'background' | 'logo' | 'fonts' | 'fields';

/** A place in the editor: the name, a value of the design (`page`,
 * `paper`, `background`, `logo`, `fonts`, `fields`), a font of its own,
 * or a field (`key` its value, e.g. `x` or `font`; `null` for the
 * field as a whole). */
export type DesignPlace =
  | { area: 'name' }
  | { area: 'design'; key: DesignValueKey }
  | { area: 'font'; index: number }
  | { area: 'field'; index: number; key: string | null };

/** The place of the field the service names (`design.fields[3].x`, `name`)
 * or the rules in the browser do (`certificate.fields[3].x`); `null` for
 * none of the editor's. */
export function fieldPlace(field: string): DesignPlace | null {
  if (field === 'name') return { area: 'name' };
  const rest = /^(?:design|certificate)\.(.+)$/.exec(field)?.[1];
  if (rest === undefined) return null;
  const inField = /^fields\[(\d+)\](?:\.([a-z_]+)(?:\.([a-z_]+))?)?/.exec(rest);
  if (inField) {
    // A value of a shadow or a box by the key the form gives it.
    const [, index, key, inner] = inField;
    const nested = key !== undefined && inner !== undefined && NESTED.includes(key);
    return { area: 'field', index: Number(index), key: nested ? `${key}.${inner}` : (key ?? null) };
  }
  const font = /^fonts\[(\d+)\]/.exec(rest);
  if (font) return { area: 'font', index: Number(font[1]) };
  const value = /^(page|paper|background|logo|fonts|fields)(?:[.[].*)?$/.exec(rest);
  if (value) return { area: 'design', key: value[1] as DesignValueKey };
  return null;
}

/** Where `design` names the file at `path`; `null` where it does not. */
function pathPlace(design: CertificateLayout, path: string): DesignPlace | null {
  if (design.background?.file === path) return { area: 'design', key: 'background' };
  if (design.logo === path) return { area: 'design', key: 'logo' };
  const font = design.fonts.findIndex((each) => each.files.some((file) => file.file === path));
  if (font >= 0) return { area: 'font', index: font };
  const field = design.fields.findIndex((each) => each.kind === 'image' && each.file === path);
  if (field >= 0) return { area: 'field', index: field, key: 'file' };
  return null;
}

/** A refusal shown at its place: `certificate_design_invalid` with a
 * `field` of the editor, or a `file` the draft names; its text the
 * reason's (the code's for a reason this UI does not know); `null` for any
 * other refusal. */
export function refusalPlace(
  error: unknown,
  draft: CertificateDraft,
  t: Translate,
): { place: DesignPlace; text: string } | null {
  if (!(error instanceof ApiError) || error.code !== 'certificate_design_invalid') return null;
  const { field, file, reason } = error.details;
  const place =
    field !== undefined
      ? fieldPlace(field)
      : file !== undefined
        ? pathPlace(draft.design, file)
        : null;
  if (place === null) return null;
  return { place, text: reasonOnlyText(t, reason) ?? apiErrorText(error, t) };
}

/** A problem the editor finds before saving, at its place. */
export interface DraftProblem {
  place: DesignPlace;
  reason: Reason;
}

/** What keeps the draft from being saved by the rules the service checks
 * (`certificateProblems` at `design`, the API's names), each at its place:
 * the name (1 to 60 characters, not blank, no control characters), then
 * the design's values and fields. */
export function draftProblems(draft: CertificateDraft): DraftProblem[] {
  const problems: DraftProblem[] = [];
  const name = draft.name;
  if (
    name.trim() === '' ||
    [...name].length > MAX_NAME ||
    /[\u0000-\u001f\u007f-\u009f]/.test(name)
  ) {
    problems.push({ place: { area: 'name' }, reason: 'bad_value' });
  }
  for (const problem of certificateProblems(draft.design, 'design')) {
    const place = fieldPlace(problem.field);
    if (place !== null) problems.push({ place, reason: problem.reason });
  }
  return problems;
}

// ---- the editor's form ----

/** The name of a copy of the design `name`. */
export function copyName(t: Translate, name: string): string {
  return t('certificate_designs.editor.copy_name', { name });
}

/** A new field of `kind` as the editor adds it: `newField`, a text field
 * with a text in the UI language. */
export function editorField(
  kind: CertificateFieldKind,
  page: CertificatePage,
  t: Translate,
): CertificateField {
  return kind === 'text'
    ? newField(kind, page, { text: t('certificate_designs.editor.new_text') })
    : newField(kind, page);
}

/** The draft with a new field of the kind `image` on top that shows
 * `image` (`setFieldImage`); unchanged for a file that is no image or a
 * design with as many fields as it may have. */
export function addImageField(
  draft: CertificateDraft,
  image: Blob,
  objectUrl: ObjectUrl = objectUrlOf,
): CertificateDraft {
  if (!canAddField(draft.design) || extensionOf(image, 'image') === null) return draft;
  const field = newField('image', draft.design.page, { file: '' });
  const added = { ...draft, design: addField(draft.design, field) };
  return setFieldImage(added, added.design.fields.length - 1, image, objectUrl);
}

/** The draft with the file `index` of its own font `family` covering
 * `weight` (empty: not given) and in `style`. */
export function setFontFile(
  draft: CertificateDraft,
  family: string,
  index: number,
  change: { weight?: string; style?: 'normal' | 'italic' },
): CertificateDraft {
  const fonts = draft.design.fonts.map((font) => {
    if (font.family !== family) return font;
    const files = font.files.map((file, at) => {
      if (at !== index) return file;
      const next = { ...file, ...change };
      if (next.weight !== undefined && next.weight.trim() === '') delete next.weight;
      return next;
    });
    return { ...font, files };
  });
  return { ...draft, design: { ...draft.design, fonts } };
}

/** A value of a field as the editor's form names it: its frame, text and
 * image, the parts of its font (`family`, `weight`, `style`) and the
 * rest of its look. */
export type FieldFormKey =
  | 'x'
  | 'y'
  | 'gap'
  | 'width'
  | 'height'
  | 'text'
  | 'file'
  | 'family'
  | 'weight'
  | 'style'
  | 'size'
  | 'min_size'
  | 'wrap_size'
  | 'color'
  | 'align'
  | 'valign'
  | 'line_height'
  | 'letter_spacing'
  | 'balance_spacing'
  | 'uppercase'
  | 'scale_by_digits'
  | 'layout'
  | 'label_size'
  | 'label_color'
  | 'label_letter_spacing'
  | 'label_uppercase'
  | 'label_gap'
  | 'rule_color'
  | 'rule_width'
  | 'divider_width'
  | 'padding'
  | 'line_color'
  | 'line_width'
  | 'thickness'
  | 'fit'
  | 'rotate'
  | 'border_color'
  | 'border_width'
  | 'border_style'
  | 'radius'
  | 'skew'
  | 'label_above'
  | 'cell_gap'
  | 'icon_size'
  | `shadow.${ShadowKey}`
  | `box.${BoxKey}`
  | `cell.${BoxKey}`;

/** The keys of a text's shadow. */
type ShadowKey = 'x' | 'y' | 'color';
/** The keys of a box behind a text, round an image or round a value. */
type BoxKey =
  | 'fill'
  | 'border_color'
  | 'border_width'
  | 'border_style'
  | 'radius'
  | 'skew'
  | 'padding_x'
  | 'padding_y';
/** The objects of a field whose keys the form names as `<object>.<key>`. */
const NESTED = ['shadow', 'box', 'cell'];

const FONT_KEYS: readonly string[] = ['family', 'weight', 'style'];

/**
 * The form of a field on a `page` page, in groups (`frame`; `text`, with
 * `values` or `line` for those kinds; or `image`), as descriptions for
 * the form's components: the frame in mm on the page, the sizes in pt as
 * the rules allow them, the font among the design's own `families`, the
 * bundled and the generic ones (a family not among them stays offered,
 * so its problem shows). Labels in the UI language.
 */
export function fieldForm(
  field: CertificateField,
  page: CertificatePage,
  families: readonly string[],
  t: Translate,
): DescribedGroup[] {
  const size = pageSize(page);
  // A key of a shadow has a label of its own, one of a box the label of
  // the same key of a field of the kind `box`.
  const label = (key: FieldFormKey) =>
    t(
      `certificate_designs.editor.value.${key.startsWith('shadow.') ? key.replace('.', '_') : key.replace(/^(box|cell)\./, '')}` as MessageKey,
    );
  const help = (key: string) => t(`certificate_designs.editor.help.${key}` as MessageKey);
  const option = (key: FieldFormKey, value: string) => ({
    value,
    label: t(
      `certificate_designs.editor.${key.replace(/^(box|cell)\./, '')}.${value}` as MessageKey,
    ),
  });
  const number = (
    key: FieldFormKey,
    min: number,
    max: number,
    unit: string,
    step = 0.1,
  ): DescribedField => ({
    type: 'number',
    key,
    label: label(key),
    min,
    max,
    step,
    unit,
    required: true,
  });
  const toggle = (key: FieldFormKey): DescribedField => ({
    type: 'switch',
    key,
    label: label(key),
  });
  const color = (key: FieldFormKey): DescribedField => ({
    type: 'color',
    key,
    label: label(key),
    required: true,
    default: '#000000',
  });
  const choice = (key: FieldFormKey, values: string[]): DescribedField => ({
    type: 'choice',
    key,
    label: label(key),
    required: true,
    options: values.map((value) => option(key, value)),
  });
  const group = (key: string, fields: DescribedField[]): DescribedGroup => ({
    type: 'group',
    key,
    label: t(`certificate_designs.editor.group.${key}` as MessageKey),
    fields,
  });
  /** The values of a box, as the object `at` holds them (none of them
   * needed), or as a field of the kind `box` does (its padding left out). */
  const boxFields = (at: 'box.' | 'cell.' | ''): DescribedField[] => {
    const key = (name: BoxKey) => `${at}${name}` as FieldFormKey;
    const optional = (described: DescribedField): DescribedField =>
      at === '' ? described : ({ ...described, required: false } as DescribedField);
    const fields = [
      ...(at === '' ? [] : [optional(color(key('fill')))]),
      optional(color(key('border_color'))),
      optional(number(key('border_width'), 0, 5, 'mm', 0.01)),
      optional(choice(key('border_style'), ['solid', 'dashed'])),
      optional(number(key('radius'), 0, 150, 'mm')),
      { ...optional(number(key('skew'), -45, 45, '°')), help: help('skew') },
    ];
    if (at !== '') {
      fields.push(
        optional(number(key('padding_x'), 0, 20, 'mm')),
        optional(number(key('padding_y'), 0, 20, 'mm')),
      );
    }
    return fields;
  };
  const groups = [
    group('frame', [
      number('x', 0, size.width - MIN_FIELD_EDGE, 'mm'),
      field.follows === undefined
        ? number('y', 0, size.height - MIN_FIELD_EDGE, 'mm')
        : { ...number('gap', -size.height, size.height, 'mm'), help: help('gap') },
      number('width', MIN_FIELD_EDGE, size.width, 'mm'),
      number('height', MIN_FIELD_EDGE, size.height, 'mm'),
      { ...number('rotate', -180, 180, '°'), help: help('rotate') },
    ]),
  ];
  if (field.kind === 'line' || field.kind === 'box') {
    const shape = [color('color')];
    if (field.kind === 'line') shape.push(number('thickness', 0.05, 10, 'mm', 0.01));
    else shape.push(...boxFields(''));
    groups.push(group('shape', shape));
    return groups;
  }
  if (!isTextKind(field.kind)) {
    const image: DescribedField[] =
      field.kind === 'image'
        ? [
            {
              type: 'image',
              key: 'file',
              label: label('file'),
              required: true,
              accept: IMAGE_ACCEPT,
              max_bytes: THEME_IMAGE_BYTES,
            },
          ]
        : [];
    groups.push(
      group('image', [
        ...image,
        choice('fit', ['contain', 'cover']),
        choice('align', ['left', 'center', 'right']),
        choice('valign', ['top', 'middle', 'bottom']),
      ]),
      { ...group('frame_box', boxFields('box.')) },
    );
    return groups;
  }
  const own = families.map((family) => ({
    value: family,
    label: t('certificate_designs.editor.own_font', { family }),
  }));
  const offered = [
    ...own,
    ...bundledFonts.map((font) => ({ value: font.family, label: font.family })),
    ...GENERIC_FONT_FAMILIES.map((family) => ({ value: family, label: family })),
  ];
  const current = fieldValue(field, 'family');
  if (typeof current === 'string' && !offered.some((each) => each.value === current)) {
    offered.unshift({ value: current, label: current });
  }
  const text: DescribedField[] = [];
  if (field.kind === 'text' || field.kind === 'signature') {
    text.push({
      type: 'text',
      key: 'text',
      label: label('text'),
      help: help('text'),
      required: true,
      max_length: MAX_TEXT_CHARS,
    });
  }
  text.push(
    { type: 'choice', key: 'family', label: label('family'), required: true, options: offered },
    {
      type: 'number',
      key: 'weight',
      label: label('weight'),
      help: help('weight'),
      min: 1,
      max: 1000,
      step: 1,
      required: true,
    },
    choice('style', ['normal', 'italic']),
    number('size', MIN_TEXT_SIZE, MAX_TEXT_SIZE, 'pt'),
    { ...number('min_size', MIN_TEXT_SIZE, MAX_TEXT_SIZE, 'pt', 0.01), help: help('min_size') },
    { ...number('wrap_size', MIN_TEXT_SIZE, MAX_TEXT_SIZE, 'pt', 0.01), help: help('wrap_size') },
    color('color'),
    choice('align', ['left', 'center', 'right']),
    { ...choice('valign', ['top', 'middle', 'bottom']), help: help('valign') },
    number('line_height', 0.5, 3, '', 0.01),
    number('letter_spacing', -0.5, 2, 'em', 0.001),
    { ...toggle('balance_spacing'), help: help('balance_spacing') },
    toggle('uppercase'),
  );
  if (field.kind === 'place')
    text.push({ ...toggle('scale_by_digits'), help: help('scale_by_digits') });
  // Sizes in pt to a hundredth.
  const pt = text.find((each) => each.key === 'size');
  if (pt !== undefined && pt.type === 'number') pt.step = 0.01;
  groups.push(group('text', text));
  const shadowColor = color('shadow.color');
  groups.push(
    group('shadow', [
      { ...number('shadow.x', -10, 10, 'mm'), required: false },
      { ...number('shadow.y', -10, 10, 'mm'), required: false },
      { ...shadowColor, required: false },
    ]),
    group('box', boxFields('box.')),
  );
  if (field.kind === 'values') {
    groups.push(
      group('values', [
        choice('layout', ['row', 'column', 'table']),
        number('label_size', MIN_TEXT_SIZE, MAX_TEXT_SIZE, 'pt', 0.01),
        color('label_color'),
        number('label_letter_spacing', -0.5, 2, 'em', 0.001),
        toggle('label_uppercase'),
        number('label_gap', 0, 20, 'mm'),
        color('rule_color'),
        number('rule_width', 0, 5, 'mm', 0.01),
        number('divider_width', 0, 5, 'mm', 0.01),
        number('padding', 0, 20, 'mm'),
        { ...toggle('label_above'), help: help('label_above') },
        number('cell_gap', 0, 20, 'mm'),
        number('icon_size', 1, 50, 'mm'),
      ]),
      group('cell', boxFields('cell.')),
    );
  }
  if (field.kind === 'signature') {
    groups.push(group('line', [color('line_color'), number('line_width', 0, 5, 'mm', 0.01)]));
  }
  return groups;
}

/** The value of `field` the form names `key`; `null` where it has none.
 * `gap` is that of the field it follows. */
export function fieldValue(
  field: CertificateField,
  key: FieldFormKey,
): string | number | boolean | null {
  const record = field as unknown as Record<string, unknown>;
  const [object, inner] = key.split('.');
  const value = FONT_KEYS.includes(key)
    ? (record.font as Record<string, unknown> | undefined)?.[key]
    : key === 'gap'
      ? field.follows?.gap
      : inner !== undefined
        ? (record[object] as Record<string, unknown> | undefined)?.[inner]
        : record[key];
  return typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean'
    ? value
    : null;
}

/** `field` with the value the form names `key` set to `value` (as it is,
 * so that the checks name what is wrong); the same field for a value its
 * kind has not. */
export function withFieldValue(
  field: CertificateField,
  key: FieldFormKey,
  value: string | number | boolean | null,
): CertificateField {
  const keys = fieldKeys(field.kind);
  if (key === 'gap') {
    if (field.follows === undefined) return field;
    return { ...field, follows: { ...field.follows, gap: value } } as CertificateField;
  }
  if (FONT_KEYS.includes(key)) {
    if (!keys.includes('font') || !('font' in field)) return field;
    return { ...field, font: { ...field.font, [key]: value } } as CertificateField;
  }
  const [object, inner] = key.split('.');
  if (inner !== undefined && NESTED.includes(object)) {
    // Emptied, a value of a shadow or a box is left out, and so is the
    // shadow or the box once it holds nothing.
    if (!keys.includes(object)) return field;
    const record = field as unknown as Record<string, Record<string, unknown> | undefined>;
    const { [inner]: _old, ...rest } = record[object] ?? {};
    const next = value === null || value === '' ? rest : { ...rest, [inner]: value };
    const { [object]: _gone, ...without } = record;
    return (Object.keys(next).length === 0
      ? without
      : { ...without, [object]: next }) as unknown as CertificateField;
  }
  if (!keys.includes(key)) return field;
  return { ...field, [key]: value } as CertificateField;
}

/** Where the form shows a problem at the field's value `key` (as
 * `DesignPlace` names it): the font's at its family. */
export function formKeyOf(key: string | null): string | null {
  return key === 'font' ? 'family' : key;
}

/** The text fields whose text (or the labels of values) has less contrast
 * to the paper than text should (`MIN_CONTRAST`); none with a background
 * image, whose colours are not known here. */
export function lowContrastFields(design: CertificateLayout): number[] {
  if (design.background !== undefined) return [];
  const low = (color: unknown) => {
    if (typeof color !== 'string') return false;
    const ratio = contrastRatio(color, design.paper);
    return ratio !== null && ratio < MIN_CONTRAST;
  };
  return design.fields.flatMap((field, index) => {
    if (!isTextKind(field.kind) || !('color' in field)) return [];
    const colors: unknown[] = [field.color];
    if (field.kind === 'values') colors.push(field.label_color);
    return colors.some(low) ? [index] : [];
  });
}
