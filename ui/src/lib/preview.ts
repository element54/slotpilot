// The preview of a page in a frame (PreviewFrame.svelte): which page it
// loads and at what size, and the messages between the page around the
// frame and the page in it. Made for themes, and meant for every later kind
// of extension that changes how a page looks.
//
// The frame loads the real page at the size it is made for and is scaled
// down by CSS: a race view as a preview (`preview=1`, which switches off
// everything that acts, see lib/views/preview.ts), at a scene of the sample
// race the service builds in (`GET /api/preview/sample`) or live, or the
// sample page of the interface (`/design-sample`). A theme to show, also a
// draft not saved yet whose files are `blob:` addresses, goes in as a
// message:
//
//   frame → page around it: {type: 'slotpilot.preview.ready', area}
//   page around it → frame: {type: 'slotpilot.preview.theme', area, theme}
//
// The layout editor's preview opens the view `LAYOUT_DRAFT_VIEW` at the
// size of the variant edited and sends it the draft; the frame reports
// back where it drew the grid and the blocks (their sizes depend on rows
// and columns that fit their content, known only by measuring):
//
//   page around it → frame: {type: 'slotpilot.preview.layout', layout}
//   frame → page around it: {type: 'slotpilot.preview.blocks', measure}
//
// Each side takes a message only from its own origin and from the window
// it expects (the frame from its parent, the parent from its frame), and
// the frame only a theme or a layout that keeps the rules of the service.
// See docs/development/extensions.md, "Previews".

import type { LayoutDetail, PreviewSample, PreviewScene, Theme } from './api';
import { variantNames, type LayoutFile } from './blockLayouts/format';
import { readLayout } from './blockLayouts/validate';
import type { Frame } from './frameGeometry';
import type { PreviewMeasure, Span } from './layoutEditor';
import type { Area } from './designValues';
import type { ColorScheme } from './theme';
import { isAllowedUrl } from './appearance/css';
import { fontSlots, isWeight, themeProblems } from './appearance/validate';
import { viewEntry, type ViewId } from './views/directory';
import { viewPath } from './views/route';

/** The shapes of screens a race view is made for. */
export type PreviewShape = 'wide' | 'tall' | 'phone';

/** What a preview shows: race view `view` of the display at a scene of
 * the sample race (`null`: live, the race as it is), on a screen of the
 * shape its entry names or of `shape`, or the interface's sample page. */
export type PreviewTarget =
  | { area: 'display'; view: ViewId; scene: PreviewScene | null; shape?: PreviewShape }
  | { area: 'interface' };

export interface PreviewSize {
  width: number;
  height: number;
}

/** The sample page of the interface: its typical pieces on one page. */
export const SAMPLE_PAGE_URL = '/design-sample';

/** The result id the sample race is replayed as. */
export const SAMPLE_RESULT = 0;

/** The scenes of the sample race, in the order of the replay. */
export const sceneKinds = ['start_lights', 'racing', 'paused', 'finished'] as const;

/** The scenes the service names that this UI knows, in the order of the
 * replay. */
export function sampleScenes(sample: PreviewSample): PreviewScene[] {
  return sample.scenes
    .filter((scene) => (sceneKinds as readonly string[]).includes(scene.scene))
    .sort((a, b) => a.at_ms - b.at_ms);
}

/** The address the frame loads for `target` in colour scheme `mode`
 * (`null`: the browser's). */
export function previewUrl(target: PreviewTarget, mode: ColorScheme | null): string {
  const parts: string[] = [];
  let path = SAMPLE_PAGE_URL;
  if (target.area === 'display') {
    path = viewPath(target.view);
    parts.push('preview=1');
    if (target.scene !== null) {
      parts.push(`replay=${SAMPLE_RESULT}`, `replay_at=${target.scene.at_ms}`, 'replay_paused=on');
    }
  }
  if (mode !== null) parts.push(`mode=${mode}`);
  return parts.length === 0 ? path : `${path}?${parts.join('&')}`;
}

/** The size a page is made for: a race view by the shape the target
 * names, else by its shape in the directory (the big screens across
 * 1920×1080, the timing tower upright 1080×1920, the phone 390×844), the
 * interface 1280×800. */
export function previewSize(target: PreviewTarget): PreviewSize {
  if (target.area === 'interface') return { width: 1280, height: 800 };
  return shapeSizes[target.shape ?? viewEntry(target.view)?.shape ?? 'wide'];
}

const shapeSizes = {
  wide: { width: 1920, height: 1080 },
  tall: { width: 1080, height: 1920 },
  phone: { width: 390, height: 844 },
} as const;

/** How much a page of `size` is scaled to fit into `box`, keeping its
 * shape; never above 1. */
export function previewScale(size: PreviewSize, box: PreviewSize): number {
  const scale = Math.min(box.width / size.width, box.height / size.height, 1);
  return Math.max(scale, 0);
}

/** The type of the frame's message that says it listens. */
export const PREVIEW_READY = 'slotpilot.preview.ready';
/** The type of the message with a theme for the frame. */
export const PREVIEW_THEME = 'slotpilot.preview.theme';

export interface PreviewReadyMessage {
  type: typeof PREVIEW_READY;
  area: Area;
}

export interface PreviewThemeMessage {
  type: typeof PREVIEW_THEME;
  area: Area;
  /** The theme to show in `area`; `null`: the standard. */
  theme: Theme | null;
}

/** The message the frame sends once it listens. */
export function readyMessage(area: Area): PreviewReadyMessage {
  return { type: PREVIEW_READY, area };
}

/** The message that shows `theme` in the frame's `area`: plain data (a
 * copy, not a reactive object), so that it can be posted. */
export function themeMessage(area: Area, theme: Theme | null): PreviewThemeMessage {
  return {
    type: PREVIEW_THEME,
    area,
    theme: theme === null ? null : (JSON.parse(JSON.stringify(theme)) as Theme),
  };
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

const fits = (value: unknown, check: (value: unknown) => boolean) => value === null || check(value);

/** `value` as a theme the frame may show, `null` if it is none: the
 * shape `GET /api/themes/<id>` gives, with colours and families as the
 * service's rules allow them (`themeProblems`) and every file at an
 * address the CSS generator may load (`isAllowedUrl`: a package's file or
 * a `blob:` of `origin`). */
export function previewTheme(value: unknown, origin: string): Theme | null {
  if (!isRecord(value)) return null;
  const { id, name, version, builtin, light, dark, fonts, logo, background } = value;
  if (typeof id !== 'string' || typeof name !== 'string' || typeof builtin !== 'boolean') {
    return null;
  }
  if (!fits(version, (text) => typeof text === 'string')) return null;
  if (!isRecord(fonts) || !isRecord(logo) || !isRecord(background)) return null;
  const url = (address: unknown) => typeof address === 'string' && isAllowedUrl(address, origin);
  const images = (map: Record<string, unknown>) => fits(map.light, url) && fits(map.dark, url);
  if (!images(logo) || !images(background)) return null;
  if (!['cover', 'contain', 'tile'].includes(background.fit as string)) return null;
  // The families as a manifest gives them, for the service's rules; the
  // files are checked here, as addresses.
  const families: Record<string, unknown> = {};
  for (const [slot, font] of Object.entries(fonts)) {
    if (!fontSlots.includes(slot) || !isRecord(font) || !Array.isArray(font.files)) return null;
    const filesFit = font.files.every(
      (file) =>
        isRecord(file) &&
        url(file.url) &&
        fits(file.weight ?? null, isWeight) &&
        fits(file.style ?? null, (style) => style === 'normal' || style === 'italic'),
    );
    if (!filesFit) return null;
    families[slot] =
      font.files.length === 0
        ? { family: font.family }
        : { family: font.family, files: font.files.map(() => ({ file: 'font.woff2' })) };
  }
  if (themeProblems({ light, dark, fonts: families }).length > 0) return null;
  return JSON.parse(JSON.stringify(value)) as Theme;
}

/** What `postMessage` hands over, as far as the preview reads it. */
export interface PreviewEvent {
  origin: string;
  source: unknown;
  data: unknown;
}

/** Whether `event` came from the window `from` of this page's `origin`. */
const fromOwn = (event: PreviewEvent, origin: string, from: unknown) =>
  from !== null && from !== undefined && event.origin === origin && event.source === from;

/** The theme a message to the frame in `page.area` brings: `{theme}`, or
 * `undefined` to ignore it (another origin, not from the page around the
 * frame, another area or message, or a theme that breaks a rule). */
export function receivedTheme(
  event: PreviewEvent,
  page: { origin: string; parent: unknown; area: Area },
): { theme: Theme | null } | undefined {
  if (!fromOwn(event, page.origin, page.parent)) return undefined;
  const data = event.data;
  if (!isRecord(data) || data.type !== PREVIEW_THEME || data.area !== page.area) return undefined;
  if (data.theme === null) return { theme: null };
  const theme = previewTheme(data.theme, page.origin);
  return theme === null ? undefined : { theme };
}

/** Whether `event` says that the frame `frame` of this page's `origin`
 * listens, showing `area`. */
export function isReady(event: PreviewEvent, origin: string, frame: unknown, area: Area): boolean {
  const data = event.data;
  return (
    fromOwn(event, origin, frame) &&
    isRecord(data) &&
    data.type === PREVIEW_READY &&
    data.area === area
  );
}

/** In a page shown in a frame: listens for themes for `area` and shows
 * each one that is taken (`show`), then tells the page around it that it
 * listens. Does nothing in a page that is not in a frame. Gives what stops
 * listening. */
export function listenForThemes(area: Area, show: (theme: Theme | null) => void): () => void {
  const parent = window.parent;
  if (parent === null || parent === (window as unknown)) return () => {};
  const origin = window.location.origin;
  const listener = (event: MessageEvent) => {
    const received = receivedTheme(event, { origin, parent, area });
    if (received !== undefined) show(received.theme);
  };
  window.addEventListener('message', listener);
  parent.postMessage(readyMessage(area), origin);
  return () => window.removeEventListener('message', listener);
}

// ---- the layout editor's draft ----

/** The type of the message with a layout's draft for the frame. */
export const PREVIEW_LAYOUT = 'slotpilot.preview.layout';
/** The type of the message with what the frame measured of it. */
export const PREVIEW_BLOCKS = 'slotpilot.preview.blocks';

export interface PreviewLayoutMessage {
  type: typeof PREVIEW_LAYOUT;
  /** The draft as `GET /api/layouts/{id}` gives a layout, its images at
   * the service's addresses or at `blob:` ones of the page around the
   * frame (`previewDetail`). */
  layout: LayoutDetail;
}

export interface PreviewBlocksMessage {
  type: typeof PREVIEW_BLOCKS;
  measure: PreviewMeasure;
}

/** The message that shows the draft `layout` in the frame: plain data. */
export function layoutMessage(layout: LayoutDetail): PreviewLayoutMessage {
  return { type: PREVIEW_LAYOUT, layout: JSON.parse(JSON.stringify(layout)) as LayoutDetail };
}

/** `value` as a layout the frame may draw, `null` if it is none: the shape
 * `GET /api/layouts/{id}` gives, its layout by the rules of the service
 * (`readLayout`) and every file at an address it may load (`isAllowedUrl`:
 * a package's file or a `blob:` of `origin`). */
export function previewLayout(value: unknown, origin: string): LayoutDetail | null {
  if (!isRecord(value)) return null;
  const { id, name, files } = value;
  if (typeof id !== 'string' || typeof name !== 'string' || !isRecord(files)) return null;
  const allowed = Object.values(files).every(
    (url) => typeof url === 'string' && isAllowedUrl(url, origin),
  );
  if (!allowed) return null;
  const layout: LayoutFile | null = readLayout(value.layout);
  if (layout === null) return null;
  return {
    id,
    name,
    version: typeof value.version === 'string' ? value.version : '',
    enabled: true,
    own: true,
    layout: layout as unknown as LayoutDetail['layout'],
    files: { ...(files as Record<string, string>) },
    other_files: [],
  };
}

/** The draft a message to the frame brings, `undefined` to ignore it
 * (another origin, not from the page around the frame, another message,
 * or a layout that breaks a rule). */
export function receivedLayout(
  event: PreviewEvent,
  page: { origin: string; parent: unknown },
): LayoutDetail | undefined {
  if (!fromOwn(event, page.origin, page.parent)) return undefined;
  const data = event.data;
  if (!isRecord(data) || data.type !== PREVIEW_LAYOUT) return undefined;
  return previewLayout(data.layout, page.origin) ?? undefined;
}

/** In the frame: listens for drafts of the layout editor and shows each
 * one that is taken (`show`), then tells the page around it that it
 * listens (as `listenForThemes` does, for the display). Does nothing in a
 * page that is not in a frame. Gives what stops listening. */
export function listenForLayouts(show: (layout: LayoutDetail) => void): () => void {
  const parent = window.parent;
  if (parent === null || parent === (window as unknown)) return () => {};
  const origin = window.location.origin;
  const listener = (event: MessageEvent) => {
    const received = receivedLayout(event, { origin, parent });
    if (received !== undefined) show(received);
  };
  window.addEventListener('message', listener);
  parent.postMessage(readyMessage('display'), origin);
  return () => window.removeEventListener('message', listener);
}

/** The message with what the frame measured: plain data. */
export function blocksMessage(measure: PreviewMeasure): PreviewBlocksMessage {
  return {
    type: PREVIEW_BLOCKS,
    measure: JSON.parse(JSON.stringify(measure)) as PreviewMeasure,
  };
}

/** In the frame: sends what it measured to the page around it; nothing on
 * a page that is not in a frame. */
export function sendBlocks(measure: PreviewMeasure): void {
  const parent = window.parent;
  if (parent === null || parent === (window as unknown)) return;
  parent.postMessage(blocksMessage(measure), window.location.origin);
}

const isNumber = (value: unknown): value is number =>
  typeof value === 'number' && Number.isFinite(value);

const isSpan = (value: unknown): value is Span =>
  Array.isArray(value) &&
  value.length === 2 &&
  isNumber(value[0]) &&
  isNumber(value[1]) &&
  value[0] <= value[1];

const isFrame = (value: unknown): value is Frame =>
  isRecord(value) &&
  isNumber(value.x) &&
  isNumber(value.y) &&
  isNumber(value.width) &&
  isNumber(value.height) &&
  value.width >= 0 &&
  value.height >= 0;

/** `value` as a measure of the frame, `null` if it is none: a variant,
 * the spans of its columns and rows (at least one each) and a frame or
 * `null` per block. */
export function previewMeasure(value: unknown): PreviewMeasure | null {
  if (!isRecord(value)) return null;
  const { variant, columns, rows, blocks } = value;
  if (!(variantNames as readonly unknown[]).includes(variant)) return null;
  const spans = (list: unknown) => Array.isArray(list) && list.length > 0 && list.every(isSpan);
  if (!spans(columns) || !spans(rows)) return null;
  if (!Array.isArray(blocks) || !blocks.every((block) => block === null || isFrame(block))) {
    return null;
  }
  return JSON.parse(JSON.stringify(value)) as PreviewMeasure;
}

/** What a message to the page around the frame `frame` measured,
 * `undefined` to ignore it (another origin, window or message, or not a
 * measure). */
export function receivedMeasure(
  event: PreviewEvent,
  origin: string,
  frame: unknown,
): PreviewMeasure | undefined {
  if (!fromOwn(event, origin, frame)) return undefined;
  const data = event.data;
  if (!isRecord(data) || data.type !== PREVIEW_BLOCKS) return undefined;
  return previewMeasure(data.measure) ?? undefined;
}

/** The spans of a grid's tracks from their sizes as the browser resolves
 * them (`getComputedStyle(grid).gridTemplateColumns`, e.g. `120px 80.5px`),
 * the first at `start`, `gap` apart; `null` for sizes it does not give in
 * pixels. */
export function trackSpans(template: string, start: number, gap: number): Span[] | null {
  const sizes = template.trim().split(/\s+/);
  const spans: Span[] = [];
  let at = start;
  for (const size of sizes) {
    const match = /^(\d+(?:\.\d+)?)px$/.exec(size);
    if (match === null) return null;
    const length = Number(match[1]);
    spans.push([at, at + length]);
    at += length + gap;
  }
  return spans;
}
