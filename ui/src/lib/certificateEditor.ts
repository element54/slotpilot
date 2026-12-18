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
}

/** Where a field is on the page, in mm from its top left corner. */
export interface Frame {
  x: number;
  y: number;
  width: number;
  height: number;
}

// ---- the draft ----

/** A deep copy of plain data (also of a Svelte state's). */
const copyOf = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

/** The draft of the design `detail` (as `GET /api/certificate-designs/{id}`
 * gives it) named `name`. */
export function draftFrom(detail: CertificateDesignDetail, name: string): CertificateDraft {
  return { name, design: copyOf(detail.design), saved: { ...detail.files }, added: {} };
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
  return {
    font: { family, weight, style: 'normal' },
    size,
    min_size: defaultMinSize(size),
    color,
    align: 'center',
  };
}

/** The design a new one starts on, as the service makes it: the logo, the
 * title `title`, event, place, name, drivers, car, values, location and
 * date, and the signature, on a portrait page. */
function starterLayout(title: string): CertificateLayout {
  const dark = '#1f2937';
  const grey = '#4b5563';
  const at = (x: number, y: number, width: number, height: number) => ({ x, y, width, height });
  const style = (size: number, min: number, color: string, family = DEFAULT_FAMILY, weight = 400) =>
    ({ ...textStyle(size, color, family, weight), min_size: min }) satisfies CertificateTextStyle;
  return {
    page: 'portrait',
    paper: '#ffffff',
    fonts: [],
    fields: [
      { kind: 'logo', ...at(80, 15, 50, 25), fit: 'contain' },
      { kind: 'text', text: title, ...at(15, 45, 180, 22), ...style(44, 24, dark, SERIF, 600) },
      { kind: 'event', ...at(15, 70, 180, 10), ...style(16, 9, grey) },
      { kind: 'place', ...at(55, 90, 100, 35), ...style(64, 32, dark, SERIF, 700) },
      { kind: 'name', ...at(15, 135, 180, 20), ...style(32, 16, dark, SERIF, 600) },
      { kind: 'drivers', ...at(15, 157, 180, 9), ...style(13, 8, grey) },
      { kind: 'car', ...at(15, 168, 180, 9), ...style(13, 8, grey) },
      {
        kind: 'values',
        ...at(20, 190, 170, 25),
        ...style(16, 10, dark, DEFAULT_FAMILY, 600),
        layout: 'row',
        label_size: 9,
        label_color: grey,
      },
      { kind: 'location', ...at(20, 240, 85, 8), ...style(11, 7, grey), align: 'left' },
      { kind: 'date', ...at(20, 249, 85, 8), ...style(11, 7, grey), align: 'left' },
      { kind: 'signature', ...at(120, 243, 70, 14), ...style(10, 7, grey), line_color: dark },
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
    ...design.fields.map((field) => (field.kind === 'image' ? field.file : undefined)),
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
  return { id, name: draft.name, version: '', design: draft.design, files };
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

type ObjectUrl = (file: Blob) => string;

const objectUrlOf: ObjectUrl = (file) => URL.createObjectURL(file);

const IMAGE_EXTENSIONS = ['png', 'jpg', 'jpeg', 'webp', 'svg'];
const FONT_EXTENSIONS = ['woff2', 'woff', 'ttf', 'otf'];
const IMAGE_TYPES: Record<string, string> = {
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/webp': 'webp',
  'image/svg+xml': 'svg',
};

/** The name of a file picked, `null` for a blob without one. */
const nameOf = (file: Blob) =>
  typeof File !== 'undefined' && file instanceof File ? file.name : null;

/** The extension a package takes `file` with, as an image or a font: its
 * name's, else (an image) its type's; `null` for a file of another kind. */
function extensionOf(file: Blob, kind: 'image' | 'font'): string | null {
  const extension = /\.([^./]+)$/.exec(nameOf(file) ?? '')?.[1].toLowerCase();
  const allowed = kind === 'image' ? IMAGE_EXTENSIONS : FONT_EXTENSIONS;
  if (extension !== undefined && allowed.includes(extension)) return extension;
  return kind === 'image' ? (IMAGE_TYPES[file.type] ?? null) : null;
}

/** `text` as a part of a path: lower case, `-` between words, only
 * `a-z 0-9 _ -`; `fallback` when nothing is left. */
function slug(text: string, fallback: string): string {
  const part = text
    .normalize('NFKD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 40)
    .replace(/-+$/, '');
  return part === '' ? fallback : part;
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
    [...Object.keys(draft.saved), ...Object.keys(draft.added), ...namedPaths(draft.design)].map(
      (path) => path.toLowerCase(),
    ),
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
};

/** What a field of the kinds `text` and `image` needs besides: its text
 * (`Text` if not given) and the path of its image. */
export interface FieldExtra {
  text?: string;
  file?: string;
}

const frameOf = ({ x, y, width, height }: Frame): Frame => ({ x, y, width, height });

/** The look of a text field's text; `null` for an image. */
function styleOf(field: CertificateField): CertificateTextStyle | null {
  if (!isTextKind(field.kind) || !('font' in field)) return null;
  const { font, size, min_size, color, align } = field;
  return { font: { ...font }, size, min_size, color, align };
}

/** A field of `kind` at `frame`, its text in `style`. */
function fieldOf(
  kind: CertificateFieldKind,
  frame: Frame,
  style: CertificateTextStyle,
  extra: FieldExtra,
): CertificateField {
  if (!isTextKind(kind)) {
    const image = { ...frame, fit: 'contain' as const };
    return kind === 'image'
      ? { kind, ...image, file: extra.file ?? '' }
      : { kind: kind as Exclude<ImageKind, 'image'>, ...image };
  }
  switch (kind) {
    case 'text':
      return { kind, ...frame, ...style, text: extra.text ?? 'Text' };
    case 'signature':
      return { kind, ...frame, ...style, line_color: style.color };
    case 'values':
      return {
        kind,
        ...frame,
        ...style,
        layout: 'row',
        label_size: defaultMinSize(style.size),
        label_color: style.color,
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
  return fieldOf(kind, frameOf(field), style, extra);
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

/** The handles to resize a field at: its corners and the middles of its
 * edges, clockwise from the top left. */
export const HANDLES = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'] as const;

export type Handle = (typeof HANDLES)[number];

/** A length in mm as tenths of a mm, a whole number. */
const tenths = (mm: number) => Math.round(mm * 10);

/** A length in mm on the grid as tenths: whole mm, or a tenth when
 * `free`. */
const snapped = (mm: number, free: boolean) =>
  free ? tenths(mm) : Math.round(tenths(mm) / 10) * 10;

const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high);

/** A frame from its edges in tenths. */
const frameFrom = (left: number, top: number, right: number, bottom: number): Frame => ({
  x: left / 10,
  y: top / 10,
  width: (right - left) / 10,
  height: (bottom - top) / 10,
});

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
  const { width, height } = pageSize(page);
  const [w, h] = [tenths(frame.width), tenths(frame.height)];
  const left = clamp(snapped(frame.x + dx, free), 0, tenths(width) - w);
  const top = clamp(snapped(frame.y + dy, free), 0, tenths(height) - h);
  return frameFrom(left, top, left + w, top + h);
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
  const size = pageSize(page);
  const edge = tenths(MIN_FIELD_EDGE);
  let left = tenths(frame.x);
  let top = tenths(frame.y);
  let right = left + tenths(frame.width);
  let bottom = top + tenths(frame.height);
  if (handle.includes('w')) left = clamp(snapped(frame.x + dx, free), 0, right - edge);
  if (handle.includes('e')) {
    right = clamp(snapped(frame.x + frame.width + dx, free), left + edge, tenths(size.width));
  }
  if (handle.includes('n')) top = clamp(snapped(frame.y + dy, free), 0, bottom - edge);
  if (handle.includes('s')) {
    bottom = clamp(snapped(frame.y + frame.height + dy, free), top + edge, tenths(size.height));
  }
  return frameFrom(left, top, right, bottom);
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

const ARROWS: Record<string, [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

/** `frame` moved by an arrow key `key`: 1 mm, 10 mm with Shift, kept on
 * the page; `null` for another key. */
export function nudgeFrame(
  frame: Frame,
  key: string,
  shift: boolean,
  page: CertificatePage,
): Frame | null {
  const arrow = ARROWS[key];
  if (arrow === undefined) return null;
  const step = shift ? 10 : 1;
  return moveFrame(frame, arrow[0] * step, arrow[1] * step, page, true);
}

// ---- hits and handles ----

/** A point on the page, in mm from its top left corner. */
export interface Point {
  x: number;
  y: number;
}

/** Where `handle` of `frame` is: a corner or the middle of an edge. */
export function handlePoint(frame: Frame, handle: Handle): Point {
  const x = handle.includes('w')
    ? frame.x
    : handle.includes('e')
      ? frame.x + frame.width
      : frame.x + frame.width / 2;
  const y = handle.includes('n')
    ? frame.y
    : handle.includes('s')
      ? frame.y + frame.height
      : frame.y + frame.height / 2;
  return { x, y };
}

const holds = (frame: Frame, { x, y }: Point) =>
  x >= frame.x && x <= frame.x + frame.width && y >= frame.y && y <= frame.y + frame.height;

/** The handle of `frame` nearest to `point`, if it is within `reach` mm
 * of it across and down (outside the field too); `null` when none is.
 * Inside the field the reach is at most a quarter of its shorter side,
 * so a small field can still be grabbed to move it. */
export function handleAt(frame: Frame, point: Point, reach: number): Handle | null {
  const near = holds(frame, point)
    ? Math.min(reach, Math.min(frame.width, frame.height) / 4)
    : reach;
  let found: Handle | null = null;
  let nearest = Infinity;
  for (const handle of HANDLES) {
    const at = handlePoint(frame, handle);
    const [dx, dy] = [Math.abs(point.x - at.x), Math.abs(point.y - at.y)];
    if (dx > near || dy > near) continue;
    const distance = Math.hypot(dx, dy);
    if (distance < nearest) [found, nearest] = [handle, distance];
  }
  return found;
}

/** The index of the field drawn last whose frame holds `point` (its
 * edges too), `null` when none does. */
export function fieldAt(fields: readonly Frame[], point: Point): number | null {
  for (let index = fields.length - 1; index >= 0; index--) {
    if (holds(fields[index], point)) return index;
  }
  return null;
}

/** What a pointer at `point` takes hold of: a handle of the `selected`
 * field within `reach` mm, else the field drawn last there, to move it;
 * `null` on the bare page. */
export function pickAt(
  fields: readonly Frame[],
  selected: number | null,
  point: Point,
  reach: number,
): { index: number; handle: Handle | 'move' } | null {
  const frame = selected === null ? undefined : fields[selected];
  if (selected !== null && frame !== undefined) {
    const handle = handleAt(frame, point, reach);
    if (handle !== null) return { index: selected, handle };
  }
  const index = fieldAt(fields, point);
  return index === null ? null : { index, handle: 'move' };
}

/** The CSS cursor of a handle: the way it resizes. */
export function handleCursor(handle: Handle): string {
  if (handle === 'n' || handle === 's') return 'ns-resize';
  if (handle === 'e' || handle === 'w') return 'ew-resize';
  return handle === 'nw' || handle === 'se' ? 'nwse-resize' : 'nesw-resize';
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
    y: mm(field.y),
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

/** `frame` kept on a `page` page: no wider or higher than it, pushed back
 * onto it. */
function onPage<F extends Frame>(frame: F, page: CertificatePage): F {
  const size = pageSize(page);
  const width = Math.min(frame.width, size.width);
  const height = Math.min(frame.height, size.height);
  const x = Math.min(frame.x, (tenths(size.width) - tenths(width)) / 10);
  const y = Math.min(frame.y, (tenths(size.height) - tenths(height)) / 10);
  return { ...frame, x, y, width, height };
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
 * one, maybe a copy of `copyOf` with its design and files. */
export interface SaveTarget {
  editing: string | null;
  copyOf: string | null;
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
 * Saves `draft`: makes the design first if it is new (`created` gets its
 * id at once, so that saving again after a refusal changes it), then puts
 * its new files, then sends its name and design. A refusal stops it there
 * and is thrown, after the files put so far are deleted again (the
 * service keeps a file put but never named).
 */
export async function saveDesign(
  api: CertificateDesignCalls,
  target: SaveTarget,
  draft: CertificateDraft,
  created: (id: string) => void = () => {},
): Promise<CertificateDesignDetail> {
  const change = designChange(draft);
  let id = target.editing;
  if (id === null) {
    id = (await api.createCertificateDesign(change.name, target.copyOf)).id;
    created(id);
  }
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
  const inField = /^fields\[(\d+)\](?:\.([a-z_]+))?/.exec(rest);
  if (inField) return { area: 'field', index: Number(inField[1]), key: inField[2] ?? null };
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
  | 'width'
  | 'height'
  | 'text'
  | 'file'
  | 'family'
  | 'weight'
  | 'style'
  | 'size'
  | 'min_size'
  | 'color'
  | 'align'
  | 'layout'
  | 'label_size'
  | 'label_color'
  | 'line_color'
  | 'fit';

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
  const label = (key: FieldFormKey) => t(`certificate_designs.editor.value.${key}` as MessageKey);
  const help = (key: string) => t(`certificate_designs.editor.help.${key}` as MessageKey);
  const option = (key: FieldFormKey, value: string) => ({
    value,
    label: t(`certificate_designs.editor.${key}.${value}` as MessageKey),
  });
  const number = (key: FieldFormKey, min: number, max: number, unit: string): DescribedField => ({
    type: 'number',
    key,
    label: label(key),
    min,
    max,
    step: 0.1,
    unit,
    required: true,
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
  const groups = [
    group('frame', [
      number('x', 0, size.width - MIN_FIELD_EDGE, 'mm'),
      number('y', 0, size.height - MIN_FIELD_EDGE, 'mm'),
      number('width', MIN_FIELD_EDGE, size.width, 'mm'),
      number('height', MIN_FIELD_EDGE, size.height, 'mm'),
    ]),
  ];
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
    groups.push(group('image', [...image, choice('fit', ['contain', 'cover'])]));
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
  if (field.kind === 'text') {
    text.push({
      type: 'text',
      key: 'text',
      label: label('text'),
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
    { ...number('min_size', MIN_TEXT_SIZE, MAX_TEXT_SIZE, 'pt'), help: help('min_size') },
    color('color'),
    choice('align', ['left', 'center', 'right']),
  );
  groups.push(group('text', text));
  if (field.kind === 'values') {
    groups.push(
      group('values', [
        choice('layout', ['row', 'column']),
        number('label_size', MIN_TEXT_SIZE, MAX_TEXT_SIZE, 'pt'),
        color('label_color'),
      ]),
    );
  }
  if (field.kind === 'signature') groups.push(group('line', [color('line_color')]));
  return groups;
}

/** The value of `field` the form names `key`; `null` where it has none. */
export function fieldValue(field: CertificateField, key: FieldFormKey): string | number | null {
  const record = field as unknown as Record<string, unknown>;
  const value = FONT_KEYS.includes(key)
    ? (record.font as Record<string, unknown> | undefined)?.[key]
    : record[key];
  return typeof value === 'string' || typeof value === 'number' ? value : null;
}

/** `field` with the value the form names `key` set to `value` (as it is,
 * so that the checks name what is wrong); the same field for a value its
 * kind has not. */
export function withFieldValue(
  field: CertificateField,
  key: FieldFormKey,
  value: string | number | null,
): CertificateField {
  const keys = fieldKeys(field.kind);
  if (FONT_KEYS.includes(key)) {
    if (!keys.includes('font') || !('font' in field)) return field;
    return { ...field, font: { ...field.font, [key]: value } } as CertificateField;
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
