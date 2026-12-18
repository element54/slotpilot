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
// Each side takes a message only from its own origin and from the window
// it expects (the frame from its parent, the parent from its frame), and
// the frame only a theme that keeps the rules of the service. See
// docs/development/extensions.md, "Previews".

import type { PreviewSample, PreviewScene, Theme } from './api';
import type { Area } from './designValues';
import type { ColorScheme } from './theme';
import { isAllowedUrl } from './appearance/css';
import { fontSlots, isWeight, themeProblems } from './appearance/validate';
import { viewEntry } from './views/directory';
import { CHOOSER_URL, type Design } from './views/route';

/** What a preview shows: a race view of the display at a scene of the
 * sample race (`null`: live, the race as it is), or the interface's sample
 * page. */
export type PreviewTarget =
  { area: 'display'; design: Design; scene: PreviewScene | null } | { area: 'interface' };

export interface PreviewSize {
  width: number;
  height: number;
}

/** The sample page of the interface: its typical pieces on one page. */
export const SAMPLE_PAGE_URL = '/design-sample';

/** The result id the sample race is replayed as. */
const SAMPLE_RESULT = 0;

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
    path = `${CHOOSER_URL}/${target.design}`;
    parts.push('preview=1');
    if (target.scene !== null) {
      parts.push(`replay=${SAMPLE_RESULT}`, `replay_at=${target.scene.at_ms}`, 'replay_paused=on');
    }
  }
  if (mode !== null) parts.push(`mode=${mode}`);
  return parts.length === 0 ? path : `${path}?${parts.join('&')}`;
}

/** The size a page is made for: a race view by its shape in the directory
 * (the big screens across 1920×1080, the timing tower upright 1080×1920,
 * the phone 390×844), the interface 1280×800. */
export function previewSize(target: PreviewTarget): PreviewSize {
  if (target.area === 'interface') return { width: 1280, height: 800 };
  return shapeSizes[viewEntry(target.design)?.shape ?? 'wide'];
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
