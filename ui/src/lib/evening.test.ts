import { describe, expect, it } from 'vitest';
import type { EveningDetail, EveningRow, EveningTemplateInput } from './api';
import { translate, type Language } from './i18n';
import {
  cellText,
  DayEnd,
  dayStep,
  eveningCertificatesOf,
  eveningPodiumIndices,
  eveningTexts,
  mayRepeat,
  maySkip,
  missingSections,
  nextSectionText,
  placeText,
  planOf,
  sectionTitle,
  setUpText,
  startText,
  templateProblem,
  stepText,
} from './evening';
import { imagesOf } from './certificates';
import { SLOTPILOT_PRINT_LOGO, certificateLogos, printTrackLogo } from './printLogo';

const tIn =
  (language: Language) =>
  (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
    translate(language, key, params);
const t = tIn('en');

const section = (
  kind: 'practice' | 'qualifying' | 'race',
  status: 'pending' | 'done' | 'skipped',
  result: number | null = null,
) => ({
  kind,
  race_profile: kind,
  profile_name: `${kind} profile`,
  status,
  result,
  started_at: result === null ? null : '2026-12-11T18:00:00Z',
  name: null,
});

const row = (patch: Partial<EveningRow>): EveningRow => ({
  competitor: { key: 'd1', name: 'Anna', short_name: 'ANN', driver: 1, team: false },
  place: 1,
  place_to: null,
  disqualified: false,
  cells: [],
  pole: false,
  best_lap_s: null,
  fastest_lap: false,
  ...patch,
});

const detail: EveningDetail = {
  evening: {
    id: 4,
    name: 'Club night',
    title: 'Club night',
    started_at: '2026-12-11T17:30:00Z',
    finished_at: null,
    status: 'under_way',
    day: {
      date: null,
      track: null,
      cancelled: false,
      entrants: [],
      own_entrants: false,
      plan: [],
      own_plan: false,
      round: null,
    },
    sections: [],
    current: 3,
    running: null,
    series: null,
  },
  track_logo: null,
  overview: {
    sections: [
      section('practice', 'done', 10),
      section('qualifying', 'done', 11),
      section('race', 'done', 12),
      section('race', 'pending'),
    ],
    final_race: 2,
    final_decided: false,
    pole_from: 1,
    fastest_lap_s: 7.5,
    rows: [
      row({
        pole: true,
        best_lap_s: 7.5,
        fastest_lap: true,
        cells: [
          { place: 1, place_to: null, laps: 20, best_lap_s: 7.5, disqualified: false },
          { place: 1, place_to: null, laps: 5, best_lap_s: 7.6, disqualified: false },
          { place: 1, place_to: null, laps: 10, best_lap_s: 7.7, disqualified: false },
          null,
        ],
      }),
      row({
        competitor: { key: 'd2', name: 'Bert', short_name: 'BER', driver: 2, team: false },
        place: 2,
        place_to: 3,
        best_lap_s: 8,
      }),
      row({
        competitor: { key: 't3', name: 'Red Team', short_name: 'RED', driver: null, team: true },
        place: 4,
      }),
      row({
        competitor: { key: 'd5', name: 'Carl', short_name: 'CAR', driver: 5, team: false },
        place: null,
        disqualified: true,
      }),
    ],
  },
};

describe('the plan of an evening', () => {
  it('names each section by its number, kind and race profile', () => {
    expect(sectionTitle(detail.overview.sections[1], 1, t)).toBe(
      '2. Qualifying · qualifying profile',
    );
  });

  it('says what comes next, or that every section is driven', () => {
    const evening = {
      id: 4,
      name: 'Club night',
      sections: detail.overview.sections,
      current: 3,
      running: null,
    };
    expect(nextSectionText(evening, t)).toBe('Next up: 4. Race · race profile');
    expect(nextSectionText({ ...evening, current: null }, t)).toBe('Every section is driven.');
    const plan = planOf(evening);
    expect(plan.map((step) => [step.status, step.next])).toEqual([
      ['done', false],
      ['done', false],
      ['done', false],
      ['pending', true],
    ]);
  });

  const inSetup = (kind: string, profile: string, current: number | null = 3) =>
    ({
      kind,
      race_profile: { id: profile, name: `The ${profile}` },
      evening: { status: 'under_way', sections: detail.overview.sections, current, running: null },
    }) as unknown as Parameters<typeof setUpText>[0];

  it('names what the start begins, also where that is not the section next', () => {
    expect(setUpText(inSetup('race', 'race'), t)).toEqual({
      next: 'Next up: 4. Race · race profile',
      beside: null,
    });
    // Another kind, another race profile, a mini race, which has none.
    const planned = 'This run is not as planned. Next in the plan: 4. Race · race profile';
    expect(setUpText(inSetup('practice', 'practice'), t)).toEqual({
      next: 'Next up: Practice · The practice',
      beside: planned,
    });
    expect(setUpText(inSetup('race', 'sprint'), t)).toEqual({
      next: 'Next up: Race · The sprint',
      beside: planned,
    });
    expect(setUpText(inSetup('mini', 'race'), t)).toEqual({
      next: 'Next up: Mini race',
      beside: planned,
    });
  });

  it('names it as what the start begins where the day is closed', () => {
    expect(startText(inSetup('race', 'race', null), t)).toBe('The start begins: Race · The race');
    expect(startText(inSetup('mini', 'race', null), t)).toBe('The start begins: Mini race');
  });

  it('names what is set up with every section driven, or without a race day', () => {
    expect(setUpText(inSetup('race', 'race', null), t)).toEqual({
      next: 'Next up: Race · The race',
      beside: 'Every section is driven.',
    });
    expect(setUpText({ ...inSetup('race', 'race'), evening: undefined }, t)).toEqual({
      next: 'Next up: Race · The race',
      beside: null,
    });
  });

  const over = (more: object = {}, state = 'over') =>
    ({
      state,
      evening: {
        id: 4,
        status: 'under_way',
        sections: detail.overview.sections,
        current: 3,
        running: null,
        ...more,
      },
    }) as unknown as Parameters<typeof dayStep>[0];

  it('names the step after a result: the section next, else closing the day', () => {
    expect(dayStep(over())).toBe('race');
    expect(stepText('race', t)).toBe('Next: Race');
    expect(dayStep(over({ current: null }))).toBe('close');
    expect(stepText('close', t)).toBe('Finish race day');
    // No result to leave, or no day open.
    expect(dayStep(over({}, 'setup'))).toBeNull();
    expect(dayStep(over({ running: 1 }))).toBeNull();
    expect(dayStep(over({ status: 'done' }))).toBeNull();
    expect(dayStep({ state: 'over' })).toBeNull();
  });

  it('shows the day to who closed it, once it is closed', () => {
    const last = over({ current: null });
    const closed = over({ current: null, status: 'done' }, 'setup');
    const end = new DayEnd();
    expect(end.follow(closed)).toBeNull();
    end.leave(last);
    expect(end.follow(last)).toBeNull();
    expect(end.follow(null)).toBeNull();
    expect(end.follow(closed)).toBe(4);
    expect(end.follow(closed)).toBeNull();
    // On to a section, or thrown away meanwhile: nothing to show.
    end.leave(over());
    expect(end.follow(closed)).toBeNull();
    end.leave(last);
    expect(end.follow(over({}, 'setup'))).toBeNull();
    expect(end.follow(closed)).toBeNull();
  });

  it('lists what is missing: sections skipped or still to drive', () => {
    expect(missingSections(detail.overview.sections)).toEqual([3]);
    expect(missingSections([section('race', 'skipped'), section('race', 'done', 1)]).length).toBe(
      1,
    );
  });

  it('skips sections still to drive and repeats those done or skipped, never while a run is under way', () => {
    const evening = { current: 1, running: null as number | null };
    expect(maySkip(evening, 1, 'pending')).toBe(true);
    expect(maySkip(evening, 0, 'done')).toBe(false);
    // The section being repeated may be skipped again.
    expect(maySkip(evening, 1, 'done')).toBe(true);
    expect(mayRepeat(evening, 0, 'done')).toBe(true);
    expect(mayRepeat(evening, 0, 'skipped')).toBe(true);
    expect(mayRepeat(evening, 2, 'pending')).toBe(false);
    expect(mayRepeat(evening, 1, 'done')).toBe(false);
    const running = { current: 1, running: 1 };
    expect(maySkip(running, 1, 'pending')).toBe(false);
    expect(mayRepeat(running, 0, 'done')).toBe(false);
  });
});

describe('the overview', () => {
  it('writes places, shared places and disqualifications', () => {
    expect(placeText(detail.overview.rows[0], t)).toBe('1.');
    expect(placeText(detail.overview.rows[1], t)).toBe('2.–3.');
    expect(placeText(detail.overview.rows[3], t)).toBe('DSQ');
    expect(placeText(row({ place: null }), t)).toBe('–');
  });

  it('writes a cell by the kind of section', () => {
    const cells = detail.overview.rows[0].cells;
    expect(cellText(cells[0], 'practice', t)).toBe('7.500');
    expect(cellText(cells[1], 'qualifying', t)).toBe('1. · 7.600');
    expect(cellText(cells[2], 'race', t)).toBe('1.');
    expect(cellText(null, 'race', t)).toBe('–');
    expect(
      cellText(
        { place: 2, place_to: 3, laps: 1, best_lap_s: null, disqualified: false },
        'race',
        t,
      ),
    ).toBe('2.–3.');
    expect(
      cellText({ place: 4, place_to: null, laps: 1, best_lap_s: 9, disqualified: true }, 'race', t),
    ).toBe('DSQ');
  });

  it('checks a template before it is saved', () => {
    const input: EveningTemplateInput = {
      name: 'Club night',
      sections: [{ kind: 'race', race_profile: 'laps-10' }],
    };
    expect(templateProblem(input)).toBeNull();
    expect(templateProblem({ ...input, name: ' ' })).toBe('api_error.empty_name');
    expect(templateProblem({ ...input, sections: [] })).toBe('api_error.invalid_evening');
    expect(templateProblem({ ...input, sections: [{ kind: 'race', race_profile: '' }] })).toBe(
      'api_error.invalid_evening',
    );
  });
});

describe('certificates of an evening', () => {
  it('gives each driver placed in the final race the place, with pole and fastest lap', () => {
    const certificates = eveningCertificatesOf(detail, 'de');
    expect(certificates.map((c) => [c.index, c.place, c.name])).toEqual([
      [0, 1, 'Anna'],
      [1, 2, 'Bert'],
      [2, 4, 'Red Team'],
    ]);
    expect(certificates[0].stats).toEqual([
      { id: 'pole', value: '7,600 s' },
      { id: 'fastest', value: '7,500 s' },
    ]);
    expect(certificates[1].stats).toEqual([]);
    expect(certificates[0].photoDriver).toBe(1);
    expect(certificates[2]).toMatchObject({ team: true, photoDriver: null });
  });

  it("show the logo for printouts, else the chosen track's logo, else none", () => {
    const certificates = eveningCertificatesOf(detail, 'de');
    const chosen = '/api/tracks/club/logo?v=3';
    const logo = (print: string | null, track: string | null) => {
      const settings = { logo: print, track_logo: track };
      return certificateLogos(null, settings, printTrackLogo(settings), null);
    };
    expect(logo('/api/print-logo?v=5', chosen)[0]).toBe('/api/print-logo?v=5');
    expect(logo(null, chosen)[0]).toBe(chosen);
    expect(logo(null, null)).toEqual([SLOTPILOT_PRINT_LOGO]);
    expect(imagesOf(certificates, ...logo(null, chosen))).toEqual([
      chosen,
      SLOTPILOT_PRINT_LOGO,
      '/api/drivers/1/photo',
      '/api/drivers/2/photo',
    ]);
  });

  it('ticks places 1 to 3 at first', () => {
    expect(eveningPodiumIndices(detail)).toEqual(new Set([0, 1]));
  });

  it('fills in the evening and its day', () => {
    expect(eveningTexts(detail, 'en', t)).toEqual({
      event: 'Club night',
      location: '',
      date: 'December 11, 2026',
      signature: 'Race control',
    });
  });
});
