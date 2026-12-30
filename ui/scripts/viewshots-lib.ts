// What `viewshots.ts` takes and how it compares: the list of pictures of
// the race views and of the certificates, their file names, the sample
// result the certificates show, and the comparison of two pictures pixel
// by pixel. Plain functions, tested with Vitest
// (`viewshots-lib.test.ts`) and run by the script under `node`, which
// strips the types.
//
// The comparison functions (`differingPixels` to `diffPicture`) also run
// in the browser, which decodes and encodes the PNG files: the script
// hands their source to the page (`pictureFunctions`). So they use nothing
// but each other and the language itself.

import { builtinViewId, builtinViewNames, type BuiltinViewName } from '../src/lib/views/viewIds.ts';

/** The race views, by the short name their pictures are named after, in
 * the order of the arrow keys; the bracket and the chaos button last. The
 * app's own list (`viewIds.ts`, which runs under plain Node). */
export const viewNames = builtinViewNames;
export type ViewName = BuiltinViewName;

/** The path of view `view`, by its id (slotpilot-<name>). */
const viewPath = (view: ViewName) => `/view/${builtinViewId(view)}`;

/** The name the pictures of the layout of one's own are named after: the
 * starter layout, which the run seeds as a package before it takes set A
 * (no view built in has this name). */
export const LAYOUT_NAME = 'layout';

/** The scenes of the sample race, in the order of the replay. */
export const sceneNames = ['start_lights', 'racing', 'paused', 'finished'] as const;
export type SceneName = (typeof sceneNames)[number];

/** Where in the sample race each scene is, in ms (`GET /api/preview/sample`). */
export type SceneTimes = Record<SceneName, number>;

export type Scheme = 'light' | 'dark';

export interface Size {
  width: number;
  height: number;
}

/** The second size every preview is taken at: the window of the race
 * views' pictures in the handbook. */
export const wideSize: Size = { width: 1280, height: 720 };

/** A phone's window, for the phone view and the chaos button live. */
const phoneSize: Size = { width: 390, height: 844 };

/** The size a view is made for, as its preview has it: the phone
 * 390×844, the timing tower upright 1080×1920, the others 1920×1080. */
export function viewSize(view: ViewName): Size {
  if (view === 'phone') return phoneSize;
  if (view === 'tower') return { width: 1080, height: 1920 };
  return { width: 1920, height: 1080 };
}

/** Whether a view shows lanes, and so the winner screen. */
const showsLanes = (view: ViewName) => view !== 'chaos' && view !== 'bracket';

/** The set a picture belongs to. */
export type ShotSet = 'preview' | 'replay' | 'live' | 'certificate';

/** A picture to take. */
export interface Shot {
  /** The file it is written to, named after the view's short name, so
   * that runs compare across a change of the views' addresses. */
  file: string;
  set: ShotSet;
  /** The view's short name, `LAYOUT_NAME` for the seeded layout, or
   * `CERTIFICATE_NAME` for a certificate. */
  view: ViewName | typeof LAYOUT_NAME | typeof CERTIFICATE_NAME;
  /** The address opened, from the service's root. */
  path: string;
  /** The window. */
  size: Size;
  /** The browser's colour scheme, also given in the link. */
  scheme: Scheme;
  /** Whether the page is logged in as race control. */
  login: boolean;
  /** Whether the chaos button's arm screen is tapped first. */
  arm: boolean;
  /** Whether it is taken after the service stopped and the page's clock
   * ran on, so the page has noticed. The last picture; only one. */
  lost: boolean;
  /** For a certificate: the design chosen in the print view (a name built
   * in, or the id of a design of one's own) and which of the pages
   * printed is taken, counting from 0. */
  certificate?: { design: string; sheet: number };
}

/** A picture of a view built in. */
export type BuiltinShot = Shot & { view: ViewName };

const sizeName = (size: Size) => `${size.width}x${size.height}`;

function shot<V extends Shot['view']>(
  fields: Pick<Shot, 'file' | 'set' | 'path' | 'size'> & { view: V } & Partial<Omit<Shot, 'view'>>,
): Shot & { view: V } {
  return { scheme: 'dark', login: false, arm: false, lost: false, ...fields };
}

/** The link of a preview of the view at `path` at the sample race's
 * moment `at`, as the previews open it (`lib/preview.ts`), with `extra` at
 * the end. */
const previewAt = (path: string, at: number, scheme: Scheme, extra = '') =>
  `${path}?preview=1&replay=0&replay_at=${at}&replay_paused=on&mode=${scheme}${extra}`;

/** The link of a preview of `view` (`previewAt`). */
const previewPath = (view: ViewName, at: number, scheme: Scheme, extra = '') =>
  previewAt(viewPath(view), at, scheme, extra);

/** Set A, the previews of the sample race: each view at each scene, light
 * and dark, at its own size and at `wideSize`; each at each scene in the
 * theme Neon, dark; the finish without the winner screen on the views with
 * lanes; and a few links with more in them. */
export function previewShots(at: SceneTimes): BuiltinShot[] {
  const shots: BuiltinShot[] = [];
  const add = (view: ViewName, name: string, scheme: Scheme, size: Size, path: string) =>
    shots.push(
      shot({
        file: `${view}-${name}-${scheme}-${sizeName(size)}.png`,
        set: 'preview',
        view,
        path,
        size,
        scheme,
      }),
    );
  for (const view of viewNames) {
    for (const scene of sceneNames) {
      for (const scheme of ['light', 'dark'] as const) {
        for (const size of [viewSize(view), wideSize]) {
          add(view, scene, scheme, size, previewPath(view, at[scene], scheme));
        }
      }
    }
  }
  for (const view of viewNames) {
    for (const scene of sceneNames) {
      const path = previewPath(view, at[scene], 'dark', '&theme=slotpilot-neon');
      add(view, `${scene}-neon`, 'dark', viewSize(view), path);
    }
  }
  for (const view of viewNames.filter(showsLanes)) {
    const path = previewPath(view, at.finished, 'dark', '&winner=off');
    add(view, 'finished-nowinner', 'dark', viewSize(view), path);
  }
  const variant = (view: ViewName, name: string, extra: string) =>
    add(
      view,
      `racing-${name}`,
      'dark',
      viewSize(view),
      previewPath(view, at.racing, 'dark', extra),
    );
  variant('tv', 'lanes-1-3', '&lanes=1,3');
  variant('tv', 'de', '&lang=de');
  variant('phone', 'lanes-2', '&lanes=2');
  return shots;
}

/** The rest of set A, the previews of the starter layout seeded as a
 * package with the id `layoutId`, opened by it as a view of one's own is:
 * its wide variant at each scene, light and dark, at 1920×1080 and at
 * `wideSize`; its upright variants at each scene, dark, at 1080×1920 and
 * as a phone; at each scene in the theme Neon, dark; and the finish
 * without the winner screen. */
export function layoutShots(at: SceneTimes, layoutId: string): Shot[] {
  // A layout's id is `<package>/<part>`, two parts of the path.
  const path = `/view/${layoutId.split('/').map(encodeURIComponent).join('/')}`;
  const wide: Size = { width: 1920, height: 1080 };
  const shots: Shot[] = [];
  const add = (name: string, scheme: Scheme, size: Size, link: string) =>
    shots.push(
      shot({
        file: `${LAYOUT_NAME}-${name}-${scheme}-${sizeName(size)}.png`,
        set: 'preview',
        view: LAYOUT_NAME,
        path: link,
        size,
        scheme,
      }),
    );
  for (const scene of sceneNames) {
    for (const scheme of ['light', 'dark'] as const) {
      for (const size of [wide, wideSize])
        add(scene, scheme, size, previewAt(path, at[scene], scheme));
    }
  }
  for (const size of [{ width: 1080, height: 1920 }, phoneSize]) {
    for (const scene of sceneNames) add(scene, 'dark', size, previewAt(path, at[scene], 'dark'));
  }
  for (const scene of sceneNames) {
    add(`${scene}-neon`, 'dark', wide, previewAt(path, at[scene], 'dark', '&theme=slotpilot-neon'));
  }
  add('finished-nowinner', 'dark', wide, previewAt(path, at.finished, 'dark', '&winner=off'));
  return shots;
}

/** Set B, the sample race replayed by each view on its own (not as a
 * preview), paused while racing: with the replay's notice and bar. The
 * phone has lanes chosen and the chaos button is armed, else they would
 * ask for lanes or a tap over the replay. */
export function replayShots(at: SceneTimes): BuiltinShot[] {
  return viewNames.map((view) =>
    shot({
      file: `replay-${view}-dark.png`,
      set: 'replay',
      view,
      path:
        `${viewPath(view)}?replay=0&replay_at=${at.racing}&replay_paused=on&mode=dark` +
        (view === 'phone' ? '&lanes=1,2' : ''),
      size: viewSize(view),
      arm: view === 'chaos',
    }),
  );
}

/** Set C, live in setup on the seeded track (with a logo and the lanes'
 * lengths), no run under way: each view logged out (the phone with two
 * lanes chosen, the chaos button on its arm screen); the TV without the
 * track's logo and asking about its sound; the phone asking for its lanes
 * and with none of the track's; the chaos button armed; logged in as race
 * control the TV, the phone, the chaos button and the bracket with race
 * control's buttons; last the armed chaos button warning of the lost
 * connection. */
export function liveShots(): BuiltinShot[] {
  const live = (
    view: ViewName,
    name: string,
    extra = '',
    more: Partial<Omit<Shot, 'view'>> = {},
  ): BuiltinShot => {
    const small = view === 'phone' || view === 'chaos';
    return shot({
      file: `live-${view}${name === '' ? '' : `-${name}`}-dark.png`,
      set: 'live',
      view,
      path: `${viewPath(view)}?mode=dark${extra}`,
      size: small ? phoneSize : viewSize(view),
      ...more,
    });
  };
  return [
    ...viewNames.map((view) => live(view, '', view === 'phone' ? '&lanes=1,2' : '')),
    live('tv', 'no-logo', '&track_logo=off'),
    live('tv', 'sound', '&sound=on'),
    live('phone', 'pick'),
    live('phone', 'no-lanes', '&lanes=9'),
    live('chaos', 'armed', '', { arm: true }),
    live('tv', 'commands', '', { login: true }),
    live('phone', 'commands', '&lanes=1,2', { login: true }),
    live('chaos', 'commands', '', { login: true, arm: true }),
    live('bracket', 'commands', '', { login: true }),
    live('chaos', 'lost', '', { arm: true, lost: true }),
  ];
}

/** Every picture of a run, in the order taken: set A with the seeded
 * layout (id `layoutId`) last, then sets B and C. */
export function allShots(at: SceneTimes, layoutId: string): Shot[] {
  return [...previewShots(at), ...layoutShots(at, layoutId), ...replayShots(at), ...liveShots()];
}

// ---------------------------------------------------------------------------
// Certificates

/** What the pictures of certificates are named after, and their `view`. */
export const CERTIFICATE_NAME = 'certificate';

/** The certificate designs built in, in the order the print view offers
 * them (`designs` in `src/lib/certificates.ts`, which does not run under
 * plain Node). */
export const certificateDesigns = ['classic', 'motorsport', 'minimal', 'retro', 'kids'] as const;

/** The name the pictures of the starter design of one's own carry. */
export const OWN_DESIGN_NAME = 'own';

/** The window a certificate is taken in: A4 upright at 96 pixels an inch,
 * the size of one printed page. */
export const a4Size: Size = { width: 794, height: 1123 };

/** What the run seeds for the certificates, after the pictures of the
 * race views: the ids of the race on the seeded track (with its logo), the
 * same race on a track profile that is gone (no track logo: the chain
 * falls back to the theme's or SlotPilot's), the race of two saved teams,
 * the driver series both races count in, and the starter design of one's
 * own. */
export interface CertificateSeed {
  race: number;
  otherTrack: number;
  team: number;
  series: number;
  own: string;
}

/** A variant of the certificates: the print view it opens and which page
 * printed it takes (places 1 to 3 are printed at first). */
export interface CertificateVariant {
  name: string;
  path: (seed: CertificateSeed) => string;
  sheet: number;
}

/** The variants each design is taken in: the winner of the race (with
 * the driver's photo, the car's image and the track's logo), the third
 * place (a long name), the winning team with its drivers, the leader of
 * the series (points, wins and rounds), and the winner of the race on a
 * track without a logo. */
export const certificateVariants: readonly CertificateVariant[] = [
  { name: 'race-1', path: (seed) => `/results/${seed.race}/certificates`, sheet: 0 },
  { name: 'race-3', path: (seed) => `/results/${seed.race}/certificates`, sheet: 2 },
  { name: 'team-1', path: (seed) => `/results/${seed.team}/certificates`, sheet: 0 },
  { name: 'series-1', path: (seed) => `/race-days/series/${seed.series}/certificates`, sheet: 0 },
  {
    name: 'race-1-no-track-logo',
    path: (seed) => `/results/${seed.otherTrack}/certificates`,
    sheet: 0,
  },
];

/** The set of certificates, taken after the others: each design built in
 * and the starter design of one's own (`OWN_DESIGN_NAME`) in each variant,
 * in the print view logged out (so choosing a design keeps nothing),
 * light and as printed, one page at a time
 * (`certificate-<design>-<variant>.png`). */
export function certificateShots(seed: CertificateSeed): Shot[] {
  const named = [
    ...certificateDesigns.map((design) => ({ name: design as string, design: design as string })),
    { name: OWN_DESIGN_NAME, design: seed.own },
  ];
  return named.flatMap(({ name, design }) =>
    certificateVariants.map((variant) =>
      shot({
        file: `${CERTIFICATE_NAME}-${name}-${variant.name}.png`,
        set: 'certificate',
        view: CERTIFICATE_NAME,
        path: variant.path(seed),
        size: a4Size,
        scheme: 'light',
        certificate: { design, sheet: variant.sheet },
      }),
    ),
  );
}

/** The drivers of the certificates, apart from those of the race views,
 * whose photos they would change; the third has a long name. */
export const certificateDrivers = [
  { first_name: 'Sophie', last_name: 'Hartmann', short_name: 'SHA' },
  { first_name: 'Lucas', last_name: 'Moreau', short_name: 'LMO' },
  { first_name: 'Annika', last_name: 'Bergström-Villanueva', short_name: 'ABV' },
  { first_name: 'Daniel', last_name: 'Weber', short_name: 'DWE' },
];

/** Their cars, one each, by the same order. */
export const certificateCars = [
  { name: 'Silver Falcon', maker: 'Acme', model: 'GT Coupé', class: 'GT3', scale: 32 },
  { name: 'Night Runner', maker: 'Acme', model: 'LMP Prototype', class: 'LMP', scale: 32 },
  { name: 'Copper Wasp', maker: 'Rapido', model: 'Touring 2000', class: 'Touring', scale: 24 },
  { name: 'Ice Comet', maker: 'Rapido', model: 'GT Sport', class: 'GT3', scale: 32 },
];

/** Two saved teams of two of these drivers each (`members` by index). */
export const certificateTeams = [
  { name: 'Night Owls', short_name: 'OWL', members: [0, 1] },
  { name: 'Rapid Foxes', short_name: 'FOX', members: [2, 3] },
];

/** The texts the certificates of the races are kept with. */
export const certificateTexts = {
  event: 'Summer Cup 2026',
  location: 'Club track',
  date: '13 June 2026',
  signature: 'Race control',
};

/** A driver as a result file names them, by their id in the file. */
interface FileDriver {
  id: number;
  name: string;
  short_name: string;
}

/** An entry of a result file, as far as the certificates need it. */
export interface FileEntry {
  position: number;
  lane: number;
  driver: FileDriver | null;
  car: { id: number; name: string } | null;
  laps: number;
  time_s: number | null;
  best_lap_s: number | null;
  penalty_s: number;
  finished: boolean;
  heats: null;
  lap_times_s: number[];
  scale: number;
  team?: { id: number; name: string; short_name: string };
  drivers?: FileDriver[];
}

const fileDriver = (index: number): FileDriver => {
  const driver = certificateDrivers[index];
  return {
    id: index + 1,
    name: `${driver.first_name} ${driver.last_name}`,
    short_name: driver.short_name,
  };
};

/** Ten laps around `base` seconds, the same each time. */
const lapTimes = (base: number) =>
  [0.42, 0.08, 0.05, 0.11, 0, 0.06, 0.03, 0.09, 0.02, 0.07].map(
    (extra) => Math.round((base + extra) * 1000) / 1000,
  );

/** A `slotpilot.result` file of a race of ten laps on `track` (a profile
 * as `{id, name, uuid}`; the service finds the track's logo by its UUID, one
 * without is of no track here), to import into a series: the four `certificateDrivers`
 * in this order, each with their car on their lane; with `teams`, the two
 * `certificateTeams` instead, each started by its first driver. */
export function certificateResult(
  track: { id: string; name: string; uuid?: string },
  teams = false,
) {
  const entrant = (position: number, base: number, car: number) => {
    const laps = lapTimes(base);
    const time = Math.round(laps.reduce((a, b) => a + b, 0) * 1000) / 1000;
    const entry: FileEntry = {
      position,
      lane: position,
      driver: null,
      car: { id: car + 1, name: certificateCars[car].name },
      laps: laps.length,
      time_s: time,
      best_lap_s: Math.min(...laps),
      penalty_s: 0,
      finished: true,
      heats: null,
      lap_times_s: laps,
      scale: certificateCars[car].scale,
    };
    return entry;
  };
  const entries: FileEntry[] = teams
    ? certificateTeams.map((team, i) => {
        const drivers = team.members.map(fileDriver);
        return {
          ...entrant(i + 1, 4.1 + i * 0.15, team.members[0]),
          driver: drivers[0],
          team: { id: i + 1, name: team.name, short_name: team.short_name },
          drivers,
        };
      })
    : certificateDrivers.map((_, i) => ({
        ...entrant(i + 1, 4.1 + i * 0.15, i),
        driver: fileDriver(i),
      }));
  return {
    format: 'slotpilot.result',
    version: 1,
    kind: 'race',
    heat: null,
    started_at: '2026-06-13T17:00:00Z',
    ended_at: '2026-06-13T17:01:00Z',
    track,
    race_profile: { id: 'summer-cup', name: 'Summer Cup' },
    length: { kind: 'laps', laps: 10 },
    entries,
    events: [],
  };
}

// ---------------------------------------------------------------------------
// The comparison, also run in the browser (see the top)

/** A decoded picture: RGBA, 4 bytes a pixel, row by row. */
export interface Picture {
  width: number;
  height: number;
  data: Uint8ClampedArray | Uint8Array;
}

/** How far a channel of a pixel (0 to 255) may differ before the pixel
 * counts as differing: the browser draws text and the edges of round
 * shapes a level or two apart from one run to the next. */
export const TOLERANCE = 2;

/** One byte a pixel, 1 where a channel of the pixel differs by more than
 * `tolerance`; `null` for pictures of different sizes. */
export function differingPixels(
  a: Picture,
  b: Picture,
  tolerance: number = TOLERANCE,
): Uint8Array | null {
  if (a.width !== b.width || a.height !== b.height) return null;
  const pixels = a.width * a.height;
  const out = new Uint8Array(pixels);
  const x = a.data;
  const y = b.data;
  for (let p = 0, i = 0; p < pixels; p++, i += 4) {
    if (
      Math.abs(x[i] - y[i]) > tolerance ||
      Math.abs(x[i + 1] - y[i + 1]) > tolerance ||
      Math.abs(x[i + 2] - y[i + 2]) > tolerance ||
      Math.abs(x[i + 3] - y[i + 3]) > tolerance
    ) {
      out[p] = 1;
    }
  }
  return out;
}

/** The pixels set in any of `masks` (each one byte a pixel, `pixels`
 * long); missing masks count as empty. */
export function unite(pixels: number, masks: (Uint8Array | null)[]): Uint8Array {
  const out = new Uint8Array(pixels);
  for (const mask of masks) {
    if (mask === null) continue;
    for (let p = 0; p < pixels; p++) if (mask[p] === 1) out[p] = 1;
  }
  return out;
}

/** The result of comparing two pictures: `same`; `masked` when they
 * differ only where the mask lets them; `differs` when they differ
 * elsewhere too; `size` when their sizes differ. `differing` counts the
 * pixels that differ outside the mask, `masked` those inside; `diff` marks
 * the former (one byte a pixel). */
export interface Comparison {
  result: 'same' | 'masked' | 'differs' | 'size';
  differing: number;
  masked: number;
  diff: Uint8Array | null;
}

/** Compares `a` and `b` outside `mask` (one byte a pixel; `null`: none),
 * letting each channel differ by `tolerance`. */
export function comparePictures(
  a: Picture,
  b: Picture,
  mask: Uint8Array | null,
  tolerance: number = TOLERANCE,
): Comparison {
  const all = differingPixels(a, b, tolerance);
  if (all === null) return { result: 'size', differing: 0, masked: 0, diff: null };
  let differing = 0;
  let masked = 0;
  for (let p = 0; p < all.length; p++) {
    if (all[p] !== 1) continue;
    if (mask !== null && mask[p] === 1) {
      masked++;
      all[p] = 0;
    } else differing++;
  }
  const result = differing > 0 ? 'differs' : masked > 0 ? 'masked' : 'same';
  return { result, differing, masked, diff: all };
}

/** A mask as a picture to keep: white where set, transparent elsewhere. */
export function maskPicture(mask: Uint8Array, width: number, height: number): Picture {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let p = 0; p < width * height; p++) {
    if (mask[p] === 1) data.set([255, 255, 255, 255], p * 4);
  }
  return { width, height, data };
}

/** The mask a picture of `maskPicture` keeps: set where not transparent. */
export function maskOf(picture: Picture): Uint8Array {
  const pixels = picture.width * picture.height;
  const out = new Uint8Array(pixels);
  for (let p = 0; p < pixels; p++) if (picture.data[p * 4 + 3] > 0) out[p] = 1;
  return out;
}

/** A picture of where `picture` differs: the picture faded, the pixels of
 * `diff` red and those of `mask` a faint blue. */
export function diffPicture(picture: Picture, diff: Uint8Array, mask: Uint8Array | null): Picture {
  const pixels = picture.width * picture.height;
  const data = new Uint8ClampedArray(pixels * 4);
  for (let p = 0, i = 0; p < pixels; p++, i += 4) {
    if (diff[p] === 1) {
      data.set([255, 0, 0, 255], i);
      continue;
    }
    const grey = (picture.data[i] + picture.data[i + 1] + picture.data[i + 2]) / 3;
    const faded = 160 + grey / 4;
    if (mask !== null && mask[p] === 1) data.set([faded * 0.7, faded * 0.8, 255, 255], i);
    else data.set([faded, faded, faded, 255], i);
  }
  return { width: picture.width, height: picture.height, data };
}

/** The source of the comparison functions, to run in a page: defines
 * them there under their own names, with `TOLERANCE`. */
export const pictureFunctions = [
  `const TOLERANCE = ${TOLERANCE};`,
  differingPixels,
  unite,
  comparePictures,
  maskPicture,
  maskOf,
  diffPicture,
]
  .map((part) => part.toString())
  .join('\n');
