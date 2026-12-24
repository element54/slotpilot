import { describe, expect, it, vi } from 'vitest';
import type { QuizSlide, Slideshow, SlideshowSettings } from '../api';
import type { Snapshot, StartLights } from '../protocol';
import {
  RETRY_MS,
  hasSlideshow,
  highlightPeriod,
  isIdle,
  moveChoice,
  slideshowValid,
  runSlideshow,
  sleep,
  slidesOf,
  type Slide,
} from './slideshow';

const settings = (more: Partial<SlideshowSettings> = {}): SlideshowSettings => ({
  slides: [
    { kind: 'records', on: true },
    { kind: 'results', on: true },
    { kind: 'series', on: true },
    { kind: 'statistics', on: true },
    { kind: 'fun_facts', on: true },
    { kind: 'quiz', on: true },
    { kind: 'images', on: true },
    { kind: 'signup', on: true },
  ],
  slide_s: 10,
  wait_s: 60,
  ...more,
});

const lap = (time_s: number, lane: number) => ({
  time_s,
  lane,
  driver: { id: 1, name: 'Anna', short_name: 'ANN' },
  car: null,
  lap: 3,
  result: 1,
  kind: 'race' as const,
  heat: null,
  mini: false,
  started_at: '2026-12-01T18:00:00Z',
  name: null,
});

const recent = (id: number) => ({
  id,
  kind: 'race' as const,
  mini: false,
  started_at: '2026-12-01T18:00:00Z',
  name: null,
  track: { id: 'home', name: 'Home' },
  race_profile: { id: 'gp', name: 'GP' },
  podium: [],
  best_lap: null,
});

const series = (id: number) => ({
  id,
  name: `Cup ${id}`,
  kind: 'drivers' as const,
  rounds: 4,
  driven: 1,
  table: { rows: [] },
});

const full = (more: Partial<Slideshow> = {}): Slideshow => ({
  settings: settings(),
  records: { track: { id: 'home', name: 'Home' }, fastest: lap(4.1, 1), lanes: [lap(4.1, 1)] },
  results: [recent(3), recent(2)],
  series: [series(1), series(2)],
  highlights: [
    { kind: 'most_wins', driver: { id: 1, name: 'Anna', short_name: 'ANN' }, value: 3, runs: 0 },
  ],
  fun_fact: null,
  quiz: null,
  images: [
    { id: 1, url: '/api/slideshow/images/1?v=1' },
    { id: 4, url: '/api/slideshow/images/4?v=2' },
  ],
  signup: null,
  ...more,
});

const quiz: QuizSlide = {
  fact: { kind: 'busiest_day', day: '2026-03-01', laps: 812 },
  answers: [508, 812, 1_300].map((value) => ({ kind: 'number', value })),
  right: 1,
  question_s: 8,
  answer_s: 6,
};

const kinds = (slides: Slide[]) =>
  slides.map((slide) =>
    slide.kind === 'series'
      ? `series ${slide.series.id}`
      : slide.kind === 'image'
        ? `image ${slide.image.id}`
        : slide.kind === 'quiz' && slide.answered
          ? 'answer'
          : slide.kind,
  );

describe('slidesOf', () => {
  it('shows every slide in the order set, a slide per series and per image', () => {
    expect(kinds(slidesOf(full()))).toEqual([
      'records',
      'results',
      'series 1',
      'series 2',
      'statistics',
      'image 1',
      'image 4',
    ]);
    const order = settings({
      slides: [
        { kind: 'images', on: true },
        { kind: 'statistics', on: false },
        { kind: 'records', on: true },
        { kind: 'results', on: false },
        { kind: 'series', on: false },
      ],
    });
    expect(kinds(slidesOf(full({ settings: order })))).toEqual(['image 1', 'image 4', 'records']);
  });

  it('has a fun fact in its place, if there is one', () => {
    const fact = { kind: 'busiest_day', day: '2026-03-01', laps: 812 } as const;
    const slides = slidesOf(full({ fun_fact: fact }));
    expect(kinds(slides).slice(4, 6)).toEqual(['statistics', 'fun_fact']);
    expect(slides).toContainEqual({ kind: 'fun_fact', fact });
  });

  it('has a quiz question in its place, first without its answer', () => {
    expect(slidesOf(full({ quiz }))[5]).toEqual({ kind: 'quiz', quiz, answered: false });
  });

  it('shows the sign-up only while it is open', () => {
    const open = full({ signup: { key: 'k1', wifi_name: 'Club' } });
    expect(kinds(slidesOf(open)).at(-1)).toBe('signup');
    expect(slidesOf(open).at(-1)).toEqual({
      kind: 'signup',
      signup: { key: 'k1', wifi_name: 'Club' },
    });
    expect(kinds(slidesOf(full()))).not.toContain('signup');
  });

  it('skips slides without content', () => {
    const bare = full({ records: null, results: [], series: [], highlights: [], images: [] });
    expect(slidesOf(bare)).toEqual([]);
    expect(kinds(slidesOf({ ...bare, highlights: full().highlights }))).toEqual(['statistics']);
  });
});

describe('isIdle', () => {
  const snapshot = (more: Partial<Snapshot>) =>
    ({ state: 'setup', start_lights: null, podium: null, heat_podium: null, ...more }) as Snapshot;

  it('is idle in setup with nothing under way', () => {
    expect(isIdle(snapshot({}), false)).toBe(true);
  });

  it('is not idle once the start lights count, a run is under way or over', () => {
    const lights: StartLights = {
      mode: 'f1',
      counting: true,
      step: 1,
      red: 1,
      green: false,
      yellow: false,
      ambers: 0,
      false_starts: [],
    };
    expect(isIdle(snapshot({ start_lights: lights }), false)).toBe(false);
    for (const state of ['running', 'paused', 'between_runs', 'over'] as const) {
      expect(isIdle(snapshot({ state }), false)).toBe(false);
    }
    const podium = { ranking: 'race' as const, entries: [], track_record: null };
    expect(isIdle(snapshot({ podium }), false)).toBe(false);
    expect(isIdle(null, false)).toBe(false);
  });

  it('leaves a race evening its plan and a run to recover its question', () => {
    const evening = { id: 1, name: 'Club night', sections: [], current: 0, running: null };
    expect(isIdle(snapshot({ evening }), false)).toBe(false);
    expect(isIdle(snapshot({}), true)).toBe(false);
  });
});

describe('hasSlideshow', () => {
  it('is on every design with lanes but the phone', () => {
    expect(hasSlideshow('slotpilot-tv')).toBe(true);
    expect(hasSlideshow('slotpilot-vintage')).toBe(true);
    expect(hasSlideshow('slotpilot-phone')).toBe(false);
    expect(hasSlideshow('slotpilot-chaos')).toBe(false);
    expect(hasSlideshow('slotpilot-bracket')).toBe(false);
  });
});

describe('highlightPeriod', () => {
  it('names the year for wins and podiums, the month for the rest', () => {
    const now = new Date(2026, 11, 16);
    expect(highlightPeriod('most_wins', now, 'de')).toBe('2026');
    expect(highlightPeriod('most_podiums', now, 'en')).toBe('2026');
    expect(highlightPeriod('most_laps', now, 'en')).toBe('December 2026');
    expect(highlightPeriod('most_consistent', now, 'de')).toBe('Dezember 2026');
  });
});

describe('runSlideshow', () => {
  /** Runs the slide show on a clock of its own until `until` ms or it
   * ends, and says what was shown when. */
  async function play(loads: (Slideshow | Error)[], until: number) {
    let now = 0;
    const shown: [number, string | null][] = [];
    const controller = new AbortController();
    let loaded = 0;
    const done = runSlideshow(
      {
        load: async () => {
          const next = loads[Math.min(loaded, loads.length - 1)];
          loaded += 1;
          if (next instanceof Error) throw next;
          return next;
        },
        show: (slide) => shown.push([now, slide === null ? null : kinds([slide])[0]]),
        sleep: async (ms, signal) => {
          if (now + ms > until) controller.abort();
          if (signal.aborted) return;
          now += ms;
        },
      },
      controller.signal,
    );
    await done;
    return { shown, loaded };
  }

  const two = full({
    settings: settings({ slide_s: 5, wait_s: 30 }),
    series: [],
    highlights: [],
    images: [],
    results: [],
    records: full().records,
  });

  it('waits, then shows each slide in turn and asks again after each round', async () => {
    const withImage = { ...two, images: [{ id: 1, url: '/a' }] };
    const { shown, loaded } = await play([withImage, two], 50_000);
    expect(shown).toEqual([
      [30_000, 'records'],
      [35_000, 'image 1'],
      [40_000, 'records'],
      [45_000, 'records'],
      [50_000, 'records'],
    ]);
    expect(loaded).toBe(4);
  });

  it('asks and answers a quiz question for the times it has', async () => {
    const { shown } = await play([{ ...two, quiz }], 63_000);
    expect(shown).toEqual([
      [30_000, 'records'],
      [35_000, 'quiz'],
      [43_000, 'answer'],
      [49_000, 'records'],
      [54_000, 'quiz'],
      [62_000, 'answer'],
    ]);
  });

  it('ends before the answer once a run begins', async () => {
    const { shown } = await play([{ ...two, quiz }], 42_000);
    expect(shown.map(([, kind]) => kind)).toEqual(['records', 'quiz']);
  });

  it('shows nothing while there is nothing to show, and asks again later', async () => {
    const bare = full({ records: null, results: [], series: [], highlights: [], images: [] });
    const { shown } = await play([{ ...bare, settings: settings({ wait_s: 0 }) }, two], RETRY_MS);
    expect(shown).toEqual([
      [0, null],
      [RETRY_MS, 'records'],
    ]);
  });

  it('tries again after a failure, and keeps what it had on a later one', async () => {
    const { shown } = await play(
      [new Error('offline'), two, new Error('offline')],
      RETRY_MS + 45_000,
    );
    expect(shown).toEqual([
      [RETRY_MS + 30_000, 'records'],
      [RETRY_MS + 35_000, 'records'],
      [RETRY_MS + 40_000, 'records'],
      [RETRY_MS + 45_000, 'records'],
    ]);
  });
});

describe('sleep', () => {
  it('ends after its time, or at once when called off', async () => {
    vi.useFakeTimers();
    try {
      const controller = new AbortController();
      let slept = false;
      const waiting = sleep(10_000, controller.signal).then(() => (slept = true));
      await vi.advanceTimersByTimeAsync(9_999);
      expect(slept).toBe(false);
      await vi.advanceTimersByTimeAsync(1);
      await waiting;
      expect(slept).toBe(true);

      const long = sleep(60_000, controller.signal);
      controller.abort();
      await long;
      await sleep(60_000, controller.signal);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('slideshow settings', () => {
  it('takes whole seconds in range', () => {
    expect(slideshowValid({ slide_s: 10, wait_s: 60 })).toBe(true);
    expect(slideshowValid({ slide_s: 3, wait_s: 0 })).toBe(true);
    expect(slideshowValid({ slide_s: 300, wait_s: 3600 })).toBe(true);
    expect(slideshowValid({ slide_s: 2, wait_s: 60 })).toBe(false);
    expect(slideshowValid({ slide_s: 10, wait_s: 3601 })).toBe(false);
    expect(slideshowValid({ slide_s: 1.5, wait_s: 60 })).toBe(false);
    expect(slideshowValid({ slide_s: null, wait_s: 60 })).toBe(false);
  });

  it('moves a slide up and down, not past either end', () => {
    const slides = settings().slides;
    const kinds = (list: typeof slides) => list.map((slide) => slide.kind);
    expect(kinds(moveChoice(slides, 1, -1))).toEqual([
      'results',
      'records',
      'series',
      'statistics',
      'fun_facts',
      'quiz',
      'images',
      'signup',
    ]);
    expect(kinds(moveChoice(slides, 3, 1))).toEqual([
      'records',
      'results',
      'series',
      'fun_facts',
      'statistics',
      'quiz',
      'images',
      'signup',
    ]);
    expect(moveChoice(slides, 0, -1)).toBe(slides);
    expect(moveChoice(slides, 7, 1)).toBe(slides);
  });
});
