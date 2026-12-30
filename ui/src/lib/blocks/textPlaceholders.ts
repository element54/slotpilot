// What the block `text` of a layout may name in braces
// (lib/placeholders.ts, the same rules as a certificate design's texts):
// the race as a view sees it, filled in live from the snapshot, the time
// of day on the display's clock and the words of the display's language.
// Names the certificates have too (`event`, `location`, `date`) mean the
// same here (certificateDesign/vocabulary.ts). A text that breaks the
// rules (a brace without its partner, a placeholder no one knows) shows
// as written, as every text did before there were placeholders; the
// layout editor tells what is wrong (`textProblem`). Nothing here may
// reach the directory of the views (docs/development/views.md, "No way
// back to the directory").

import { shownName, shownTeam } from '../driverNames';
import { CERTIFICATE_WORDS } from '../certificateDesign/vocabulary';
import { formatClock, formatDate, formatLapTime, formatRaceClock } from '../format';
import type { Language, MessageKey, Translate } from '../i18n';
import { laneLabel } from '../lanes';
import { heatLabel, heatsOf } from '../meeting';
import {
  fillTemplate,
  parseTemplate,
  unknownPlaceholder,
  type TemplatePart,
  type Vocabulary,
} from '../placeholders';
import type { Lane, Snapshot } from '../protocol';
import { eveningName } from '../raceDay';
import { sessionTitle } from '../session';
import { weatherBanner } from '../tires';
import { raceClock } from '../views/clock';
import { withEveryone } from '../views/practice';
import type { ViewSource } from '../views/viewApi';
import { timeOfDay } from './timeOfDay';

/** The values, each with the formats it may be given in, in the order the
 * editor's list offers them. */
export const VIEW_PLACEHOLDERS = {
  /** What runs and the heat on show, as the TV's head says it. */
  session: [],
  /** The kind of run: "Race", "Practice", "Qualifying", "Mini race". */
  kind: [],
  /** The heat on show ("Heat 3", "Next: Heat 4"); empty without. */
  heat: [],
  /** The name race control gave the run, else the race profile's name,
   * as on a certificate. */
  event: [],
  /** The track profile's name, as on a certificate. */
  location: [],
  /** The race day's name; empty without one. */
  evening: [],
  /** The leader's lap. */
  lap: [],
  /** The laps to drive; empty unless the race is over laps. */
  laps: [],
  /** The laps still to go; empty unless the race is over laps. */
  laps_left: [],
  /** The race clock: the time left where the run has a limit, else the
   * time driven. */
  clock: [],
  /** The time driven so far, with tenths. */
  time_driven: [],
  /** The time left; empty without a limit. */
  time_left: [],
  /** The time of day on the display's clock; `seconds` with them. */
  time_of_day: ['seconds'],
  /** Today's date, long; `short` and `weekday` shorter. */
  date: ['short', 'weekday'],
  /** The leader's name (the team's, the driver's or the lane's) once a
   * lap is driven. */
  leader: [],
  /** The fastest lap of the run so far. */
  fastest_lap: [],
  /** Who drove it, named as the leader is. */
  fastest_driver: [],
  /** The weather while it rains or a change comes; empty otherwise. */
  weather: [],
} as const satisfies Record<string, readonly string[]>;

export type ViewPlaceholder = keyof typeof VIEW_PLACEHOLDERS;

/** The words, `{t:word}`, by the message each is. Those the certificates
 * have too are the same messages. */
export const VIEW_WORDS = {
  lap: 'view.lap',
  laps: 'column.laps',
  laps_to_go: 'blocks.laps.to_go_caption',
  time: 'view.elapsed',
  time_left: 'view.remaining',
  best_lap: 'view.best_lap',
  fastest_lap: 'view.fastest_lap',
  leader: 'blocks.text.word.leader',
  heat: 'blocks.text.word.heat',
  track: 'blocks.text.word.track',
  time_of_day: 'blocks.time_of_day.title',
  date: CERTIFICATE_WORDS.date,
  weather: 'weather.label',
  race: CERTIFICATE_WORDS.race,
  driver: CERTIFICATE_WORDS.driver,
  team: CERTIFICATE_WORDS.team,
} as const satisfies Record<string, MessageKey>;

export type ViewWord = keyof typeof VIEW_WORDS;

/** What the text of a race view may name. */
export const viewVocabulary: Vocabulary = {
  names: VIEW_PLACEHOLDERS,
  words: Object.keys(VIEW_WORDS),
};

/** What a text of a race view is filled in from. */
export interface ViewTextData {
  snapshot: Snapshot;
  /** The race clock as it runs on between snapshots (`runningClock`);
   * missing: the snapshot's. */
  elapsedMs?: number;
  t: Translate;
  language: Language;
  /** The display's clock. */
  now: Date;
  /** The name race control gave the run; `null`: none, or not known. */
  runName: string | null;
}

/** How `date` writes each of its formats (`formatDate`'s styles). */
const DATE_STYLES = { short: 'medium', weekday: 'weekday' } as const;

/** What a view calls lane `index`'s entrant: its team, its driver, else
 * the lane. */
function entrantName(lanes: Lane[], index: number, t: Translate): string {
  const lane = lanes[index];
  if (lane?.team) return shownTeam(lane.team, lane.drivers);
  return laneLabel(lanes, index, t);
}

/** Whether laps were driven in the run shown: before that it has no
 * leader. */
const underWay = (snapshot: Snapshot) =>
  snapshot.state !== 'setup' &&
  snapshot.standings.some((standing) => standing.laps > 0 || standing.best_lap_ms !== null);

/** The lane with the fastest lap so far and its time; `null` before one. */
function fastest(snapshot: Snapshot): { lane: number; ms: number } | null {
  let best: { lane: number; ms: number } | null = null;
  if (snapshot.state === 'setup') return null;
  for (const standing of snapshot.standings) {
    const ms = standing.best_lap_ms;
    if (ms !== null && (best === null || ms < best.ms)) best = { lane: standing.lane, ms };
  }
  return best;
}

/** The leader's lap and the laps to drive, as the lap counter counts
 * them (lib/blocks/laps.ts). */
function lapsOf(snapshot: Snapshot): { lap: number; total: number | null } {
  const ofRace = raceClock(snapshot).laps;
  return {
    lap: ofRace?.lap ?? Math.max(0, ...snapshot.standings.map((standing) => standing.laps)),
    total: ofRace?.total ?? null,
  };
}

/** Each value, by its name, given its format. */
const VALUES: Record<ViewPlaceholder, (data: ViewTextData, format: string | null) => string> = {
  session: ({ snapshot, t }) => sessionTitle(snapshot, t),
  kind: ({ snapshot, t }) => t(`kind.${snapshot.kind}`),
  heat: ({ snapshot, t }) => heatLabel(heatsOf(snapshot), snapshot.state, t) ?? '',
  event: ({ snapshot, t, runName }) =>
    runName || (snapshot.kind === 'mini' ? t('kind.mini') : snapshot.race_profile.name),
  location: ({ snapshot }) => snapshot.track.name,
  evening: ({ snapshot, t }) => (snapshot.evening ? eveningName(snapshot.evening, t) : ''),
  lap: ({ snapshot }) => String(lapsOf(snapshot).lap),
  laps: ({ snapshot }) => {
    const { total } = lapsOf(snapshot);
    return total === null ? '' : String(total);
  },
  laps_left: ({ snapshot }) => {
    const { lap, total } = lapsOf(snapshot);
    return total === null ? '' : String(Math.max(0, total - lap));
  },
  clock: ({ snapshot, elapsedMs }) => {
    const clock = raceClock(snapshot, elapsedMs);
    return clock.counts === 'remaining' ? formatClock(clock.ms, 'up') : formatRaceClock(clock.ms);
  },
  time_driven: ({ snapshot, elapsedMs }) => formatRaceClock(elapsedMs ?? snapshot.elapsed_ms),
  time_left: ({ snapshot, elapsedMs }) => {
    const clock = raceClock(snapshot, elapsedMs);
    return clock.counts === 'remaining' ? formatClock(clock.ms, 'up') : '';
  },
  time_of_day: ({ now, language }, format) =>
    timeOfDay(now, language, { seconds: format === 'seconds' }).time,
  date: ({ now, language }, format) =>
    formatDate(now, language, DATE_STYLES[format as keyof typeof DATE_STYLES] ?? 'long'),
  leader: ({ snapshot: shown, t }) => {
    const snapshot = withEveryone(shown);
    const first = snapshot.standings[0];
    return first && underWay(snapshot) ? entrantName(snapshot.track.lanes, first.lane, t) : '';
  },
  fastest_lap: ({ snapshot }) => {
    const best = fastest(withEveryone(snapshot));
    return best === null ? '' : formatLapTime(best.ms);
  },
  fastest_driver: ({ snapshot: shown, t }) => {
    const snapshot = withEveryone(shown);
    const best = fastest(snapshot);
    return best === null ? '' : entrantName(snapshot.track.lanes, best.lane, t);
  },
  weather: ({ snapshot, t }) => {
    const banner = weatherBanner(snapshot.weather);
    return banner === null ? '' : t(banner.key, banner.params);
  },
};

/** Whether `text` keeps the rules: its braces in pairs, every placeholder
 * one of a race view. */
function fits(text: string): boolean {
  return parseTemplate(text).problem === null && unknownPlaceholder(text, viewVocabulary) === null;
}

/** What `text` shows on a race view: its placeholders filled in from
 * `data`, a line whose placeholders are all empty left out; a text
 * against the rules as written. */
export function filledViewText(text: string, data: ViewTextData): string {
  if (!/[{}]/.test(text) || !fits(text)) return text;
  return fillTemplate(
    text,
    (name, format) =>
      Object.hasOwn(VALUES, name) ? VALUES[name as ViewPlaceholder](data, format) : '',
    (word) => (Object.hasOwn(VIEW_WORDS, word) ? data.t(VIEW_WORDS[word as ViewWord]) : ''),
  );
}

/** The values `text` names, if it keeps the rules. */
function valuesOf(text: string): Extract<TemplatePart, { kind: 'value' }>[] {
  if (!fits(text)) return [];
  return parseTemplate(text)
    .lines.flat()
    .filter((part) => part.kind === 'value');
}

/** How often what `text` shows of the display's clock changes: every
 * `second` with the seconds of the time of day, every `minute` with the
 * time or the date; `null` if it shows none. */
export function textTicks(text: string): 'second' | 'minute' | null {
  const clock = valuesOf(text).filter(
    (part) => part.name === 'time_of_day' || part.name === 'date',
  );
  if (clock.length === 0) return null;
  return clock.some((part) => part.name === 'time_of_day' && part.format === 'seconds')
    ? 'second'
    : 'minute';
}

/** Whether `text` shows the race clock, which then runs on between the
 * snapshots. */
export function showsRaceClock(text: string): boolean {
  return valuesOf(text).some(
    (part) => part.name === 'clock' || part.name === 'time_driven' || part.name === 'time_left',
  );
}

/** Whether a text block showing `text` reads the name of the run from the
 * service: only for the race itself (a preview and a replay show the race
 * profile's name), and only where it names the event. */
export function runNameWanted(text: string, source: ViewSource, preview: boolean): boolean {
  return source === 'live' && !preview && valuesOf(text).some((part) => part.name === 'event');
}

/** What is wrong with `text` as a race view's text, in the editor's
 * language; `null` for nothing. The display shows such a text as
 * written. */
export function textProblem(text: string, t: Translate): string | null {
  if (parseTemplate(text).problem !== null) {
    return t('blocks.text.problem.brace', { open: '{{', close: '}}' });
  }
  const unknown = unknownPlaceholder(text, viewVocabulary);
  return unknown === null ? null : t('blocks.text.problem.unknown', { placeholder: unknown });
}

/** A placeholder to insert, as written, with its label. */
export interface PlaceholderChoice {
  value: string;
  label: string;
}

/** The editor's list of placeholders to insert: the values with their
 * formats, each with what it shows, then the words, each with the word in
 * the editor's language. */
export function placeholderChoices(
  t: Translate,
): [
  values: { label: string; options: PlaceholderChoice[] },
  words: { label: string; options: PlaceholderChoice[] },
] {
  const values = Object.entries(VIEW_PLACEHOLDERS).flatMap(([name, formats]) => [
    [`{${name}}`, `blocks.text.placeholder.${name}`] as const,
    ...formats.map(
      (format) => [`{${name}|${format}}`, `blocks.text.placeholder.${name}_${format}`] as const,
    ),
  ]);
  return [
    {
      label: t('blocks.text.insert_values'),
      options: values.map(([value, key]) => ({
        value,
        label: `${value} – ${t(key as MessageKey)}`,
      })),
    },
    {
      label: t('blocks.text.insert_words'),
      options: Object.entries(VIEW_WORDS).map(([word, key]) => ({
        value: `{t:${word}}`,
        label: `{t:${word}} – ${t(key)}`,
      })),
    },
  ];
}
