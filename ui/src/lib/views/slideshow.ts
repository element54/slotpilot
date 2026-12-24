// The slide show of the race views: while race control is in setup and
// nothing is under way, a display shows after a wait the slides race
// control chose (records, the latest races, the table of each open
// series, highlights of the statistics, a fun fact, a quiz question, own images)
// one after the other, until the start lights begin. What the slides show comes from the
// service (`GET /api/slideshow`), asked again after each round. A race
// evening's plan keeps its place in setup, and so does the question about
// a run to recover.

import type {
  FunFact,
  Highlight,
  QuizSlide,
  RecentResult,
  SlideChoice,
  SlideImage,
  SlideSeries,
  Slideshow,
  SlideshowSettings,
} from '../api';
import { formatMonth } from '../format';
import { limits } from '../limits';
import type { Snapshot } from '../protocol';
import { viewEntry, type ViewId } from './directory';

/** One slide, with what it shows. */
export type Slide =
  | { kind: 'records'; records: NonNullable<Slideshow['records']> }
  | { kind: 'results'; results: RecentResult[] }
  | { kind: 'series'; series: SlideSeries }
  | { kind: 'statistics'; highlights: Highlight[] }
  | { kind: 'fun_fact'; fact: FunFact }
  /** A question, first alone and then `answered`. */
  | { kind: 'quiz'; quiz: QuizSlide; answered: boolean }
  | { kind: 'image'; image: SlideImage }
  | { kind: 'signup'; signup: NonNullable<Slideshow['signup']> };

/** How long a display waits before it asks again after a failure, or
 * when there was nothing to show. */
export const RETRY_MS = 60_000;

/** The rows of a series' table a slide shows at most. */
export const SERIES_ROWS = 10;

/** Whether `view` has the slide show (`slideshow` in the directory):
 * every design with lanes but the phone (not the chaos button or the
 * bracket either). */
export function hasSlideshow(view: ViewId): boolean {
  return viewEntry(view)?.slideshow ?? false;
}

/** Whether a display is idle: race control in setup, no start lights, no
 * result on show, no race evening open and no run waiting to be
 * recovered (`recovery`). */
export function isIdle(snapshot: Snapshot | null, recovery: boolean): boolean {
  return (
    snapshot !== null &&
    snapshot.state === 'setup' &&
    !snapshot.start_lights &&
    !snapshot.podium &&
    !snapshot.heat_podium &&
    !snapshot.evening &&
    !recovery
  );
}

/** The slides of `show` in the order set, those turned off or without
 * anything to show left out: a slide per open series and per image. */
export function slidesOf(show: Slideshow): Slide[] {
  const slides: Slide[] = [];
  for (const { kind, on } of show.settings.slides) {
    if (!on) continue;
    if (kind === 'records' && show.records) slides.push({ kind, records: show.records });
    if (kind === 'results' && show.results.length > 0) {
      slides.push({ kind, results: show.results });
    }
    if (kind === 'series') slides.push(...show.series.map((series) => ({ kind, series })));
    if (kind === 'statistics' && show.highlights.length > 0) {
      slides.push({ kind, highlights: show.highlights });
    }
    if (kind === 'fun_facts' && show.fun_fact) {
      slides.push({ kind: 'fun_fact', fact: show.fun_fact });
    }
    if (kind === 'quiz' && show.quiz) slides.push({ kind, quiz: show.quiz, answered: false });
    if (kind === 'signup' && show.signup) slides.push({ kind, signup: show.signup });
    if (kind === 'images') {
      slides.push(...show.images.map((image) => ({ kind: 'image' as const, image })));
    }
  }
  return slides;
}

/** The period a highlight is about, as the service counts it: this year
 * for wins and podiums, this month for the rest, in `language`. */
export function highlightPeriod(kind: Highlight['kind'], now: Date, language: string): string {
  if (kind === 'most_wins' || kind === 'most_podiums') return String(now.getFullYear());
  return formatMonth(now, language);
}

/** What the slide show needs from its page. */
export interface SlideshowDriver {
  load: () => Promise<Slideshow>;
  /** Shows a slide, or nothing (`null`). */
  show: (slide: Slide | null) => void;
  /** Resolves after `ms`, or at once when `signal` is aborted. */
  sleep: (ms: number, signal: AbortSignal) => Promise<void>;
}

/** Runs the slide show until `signal` is aborted: asks what to show
 * (again after a failure, `RETRY_MS` later), waits as set, then shows
 * each slide for its time (a quiz question for its own, then with its
 * answer) and asks again after each round, keeping what it had when that
 * fails. */
export async function runSlideshow(driver: SlideshowDriver, signal: AbortSignal): Promise<void> {
  const load = async (): Promise<Slideshow | null> => {
    try {
      return await driver.load();
    } catch {
      return null;
    }
  };
  let show = await load();
  while (show === null) {
    await driver.sleep(RETRY_MS, signal);
    if (signal.aborted) return;
    show = await load();
  }
  if (signal.aborted) return;
  await driver.sleep(show.settings.wait_s * 1_000, signal);
  while (!signal.aborted) {
    const slides = slidesOf(show);
    if (slides.length === 0) {
      driver.show(null);
      await driver.sleep(RETRY_MS, signal);
    }
    for (const slide of slides) {
      if (signal.aborted) return;
      driver.show(slide);
      if (slide.kind !== 'quiz') {
        await driver.sleep(show.settings.slide_s * 1_000, signal);
        continue;
      }
      await driver.sleep(slide.quiz.question_s * 1_000, signal);
      if (signal.aborted) return;
      driver.show({ ...slide, answered: true });
      await driver.sleep(slide.quiz.answer_s * 1_000, signal);
    }
    if (signal.aborted) return;
    show = (await load()) ?? show;
  }
}

/** Resolves after `ms`, or at once when `signal` is aborted. */
export function sleep(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve) => {
    if (signal.aborted) return resolve();
    const done = () => {
      clearTimeout(timer);
      signal.removeEventListener('abort', done);
      resolve();
    };
    const timer = setTimeout(done, ms);
    signal.addEventListener('abort', done);
  });
}

/** How long a slide shows, in seconds, as the service allows it. */
export const SLIDE_SECONDS = {
  min: limits.slide_seconds_min,
  max: limits.slide_seconds_max,
} as const;
/** How long a display waits before the first slide, in seconds. */
export const WAIT_SECONDS = {
  min: limits.slide_wait_seconds_min,
  max: limits.slide_wait_seconds_max,
} as const;

const within = (value: number | null, range: { min: number; max: number }) =>
  value !== null && Number.isInteger(value) && value >= range.min && value <= range.max;

/** Whether the service takes these times: whole seconds in range. */
export function slideshowValid(settings: {
  slide_s: number | null;
  wait_s: number | null;
}): settings is Pick<SlideshowSettings, 'slide_s' | 'wait_s'> {
  return within(settings.slide_s, SLIDE_SECONDS) && within(settings.wait_s, WAIT_SECONDS);
}

/** `slides` with the one at `index` moved `step` places (-1 up, 1 down);
 * as they are at either end. */
export function moveChoice(slides: SlideChoice[], index: number, step: -1 | 1): SlideChoice[] {
  const to = index + step;
  if (index < 0 || to < 0 || to >= slides.length || index >= slides.length) return slides;
  const moved = [...slides];
  [moved[index], moved[to]] = [moved[to], moved[index]];
  return moved;
}
