import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import RaceFormPanel from './RaceFormPanel.svelte';
import RaceRun from './RaceRun.svelte';
import type { Api, Role } from './lib/api';
import type { Connection } from './lib/connection.svelte';
import { translate, type MessageKey, type Params } from './lib/i18n';
import type { PenaltyRules, Snapshot, Status } from './lib/protocol';
import { raceForm } from './lib/raceForm';
import { driverRef } from './lib/testDrivers';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);
const [anna, bert] = ['Anna', 'Bert'].map((name, id) => driverRef(id + 1, name));
const name = (lane: number) => [anna, bert][lane]?.name ?? '';

const rules = {
  catalog: [{ name: 'Cutting the track', penalty: { kind: 'time', time_ms: 5000 } }],
  stop_and_go: { stand_ms: 5000, within_laps: 3, replacement_ms: 20000 },
} as unknown as PenaltyRules;

const standing = (lane: number, more: object = {}) => ({
  lane,
  laps: 4,
  last_lap_ms: 6000,
  best_lap_ms: 5900,
  recent_laps_ms: [6100, 6000],
  gap: null,
  fuel: null,
  penalty_ms: 0,
  laps_deducted: 0,
  disqualified: false,
  finished: false,
  stop_and_go: null,
  next_change: null,
  pit_stops: 0,
  pit_stops_open: null,
  ...more,
});

const snapshot = (more: object = {}) =>
  ({
    state: 'running',
    kind: 'race',
    elapsed_ms: 24_000,
    track: {
      lanes: [
        { name: null, color: '#ff0000', driver: anna, drivers: [], team: null, car: null },
        { name: null, color: '#0000ff', driver: bert, drivers: [], team: null, car: null },
      ],
    },
    standings: [standing(1), standing(0)],
    penalties: [],
    corrections: [],
    meeting: null,
    qualifying: { length: { kind: 'laps', laps: 5 }, lane: null, run: [] },
    practice: { ranking: 'best_lap', time_limit_ms: null, standings: [] },
    start_lights: null,
    fuel: false,
    power_cut: [],
    ...more,
  }) as unknown as Snapshot;

function html(shown: Snapshot, role: Role | null, countingDown = false): string {
  return render(RaceRun, {
    props: {
      api: {} as Api,
      connection: { send: () => {} } as unknown as Connection,
      t,
      role,
      snapshot: shown,
      status: { penalty_rules: rules } as unknown as Status,
      countingDown,
      lane: name,
      onloginchange: () => {},
    },
  }).body;
}

const penaltyFor = (who: string) => `aria-label="${t('race.penalty_for', { name: who })}"`;
const correctionFor = (who: string) => `aria-label="${t('race.correction_for', { name: who })}"`;

const meeting = (more: object = {}) => ({
  order: 'manual',
  entrants: [anna, bert].map((driver) => ({ driver, car: null, team: null, drivers: [] })),
  heats: [
    { round: 'heats', driven: true, seats: [{ lane: 0, driver: 1, fuel: null }] },
    { round: 'heats', driven: false, seats: [{ lane: 0, driver: 2, fuel: null }] },
  ],
  current_heat: 1,
  shown_heat: 0,
  standings: [
    { driver: 1, heats: 1, laps: 4, time_ms: 24_100, best_lap_ms: 5900, finalist: false },
  ],
  rounds: [],
  ...more,
});

describe('the race page during a run', () => {
  it('has the buttons for a penalty and a correction at each row', () => {
    const body = html(snapshot(), 'race_control');
    for (const who of ['Anna', 'Bert']) {
      expect(body).toContain(penaltyFor(who));
      expect(body).toContain(correctionFor(who));
    }
    expect(body).toContain(t('race.entries_none'));
    expect(body).not.toContain('race-form');
    expect(body).not.toMatch(/class="[^"]*idle/);
  });

  it('offers what the kind of run has', () => {
    const qualifying = html(snapshot({ kind: 'qualifying' }), 'race_control');
    expect(qualifying).toContain(penaltyFor('Anna'));
    const practice = html(snapshot({ kind: 'practice' }), 'race_control');
    expect(practice).not.toContain(penaltyFor('Anna'));
    expect(practice).not.toContain(correctionFor('Anna'));
    expect(practice).not.toContain(t('race.entries'));
  });

  it('hides the buttons while the start lights count down, but keeps their room', () => {
    const body = html(snapshot({ state: 'setup' }), 'race_control', true);
    expect(body).toMatch(/class="[^"]*idle/);
    expect(body).toContain(t('race.entries_none'));
  });

  it('gives viewers the standings alone, over the whole width', () => {
    const body = html(snapshot(), null);
    expect(body).toContain('Anna');
    expect(body).not.toMatch(/<button/);
    expect(body).not.toContain(t('race.entries'));
    expect(body).not.toMatch(/class="columns[^"]*beside/);
  });

  it('shows viewers of a race in heats the standings over all heats beside them', () => {
    const body = html(snapshot({ meeting: meeting(), state: 'paused' }), null);
    expect(body).toMatch(/class="columns[^"]*beside/);
    expect(body).toContain(t('meeting.standings'));
    expect(body).toContain('24.100');
  });

  it('puts the heat plan above between heats, with who is ready, else below', () => {
    const places = (shown: Snapshot, countingDown = false) => {
      const body = html(shown, 'race_control', countingDown);
      return body.indexOf(t('meeting.plan')) < body.indexOf(penaltyFor('Anna')) ? 'above' : 'below';
    };
    const ready = { lanes: [0], ready: [], required: false };
    const between = snapshot({ meeting: meeting(), state: 'between_runs', ready });
    expect(places(between)).toBe('above');
    expect(html(between, 'race_control')).toContain(t('ready.mark_ready'));
    expect(places(between, true)).toBe('below');
    expect(places(snapshot({ meeting: meeting({ shown_heat: 1 }) }))).toBe('below');
    expect(places(snapshot({ meeting: meeting({ current_heat: null }), state: 'over' }))).toBe(
      'below',
    );
  });

  it('asks race control alone for the metre laps', () => {
    const waiting = snapshot({ state: 'metre_laps' });
    expect(html(waiting, 'race_control')).toContain(t('metre_lap.confirm'));
    expect(html(waiting, null)).not.toContain(t('metre_lap.confirm'));
  });

  it("asks for no metre lap after a heat that is nobody's last, but for positions after it", () => {
    const heats = meeting().heats.map((heat) => ({
      ...heat,
      seats: heat.seats.map((seat) => ({ ...seat, metre_lap: 'position' })),
    }));
    const rolling = snapshot({ state: 'metre_laps', meeting: meeting({ heats }) });
    expect(html(rolling, 'race_control')).not.toContain(t('metre_lap.confirm'));
    const between = snapshot({ state: 'between_runs', meeting: meeting({ heats }) });
    expect(html(between, 'race_control')).toContain(t('positions.save'));
    expect(html(between, null)).not.toContain(t('positions.save'));
    // Where the heats finish the lap, nothing is asked for.
    const other = snapshot({ state: 'between_runs', meeting: meeting() });
    expect(html(other, 'race_control')).not.toContain(t('positions.save'));
  });

  it('writes the laps with the metre lap, in words for screen readers', () => {
    const over = snapshot({
      state: 'over',
      standings: [standing(0, { laps: 123, metre_lap: 47 })],
    });
    const body = html(over, null);
    expect(body.replace(/<!--.*?-->|<[^>]*>/g, '')).toContain('123,47');
    expect(body).toContain('aria-label="123 laps and 47 marks"');
  });
});

describe('a practice whose drivers take turns', () => {
  const cleo = driverRef(3, 'Cleo');
  const practice = (more: object = {}) =>
    snapshot({
      kind: 'practice',
      practice: {
        ranking: 'best_lap',
        time_limit_ms: 600_000,
        standings: [
          { driver: cleo, lane: 1, on_lane: null, laps: 9, best_lap_ms: 5_100 },
          { driver: anna, lane: 0, on_lane: 0, laps: 4, best_lap_ms: 5_300 },
          { driver: bert, lane: 1, on_lane: 1, laps: 0, best_lap_ms: null },
        ].map((entry) => ({ car: null, team: null, last_lap_ms: null, finished: false, ...entry })),
      },
      ...more,
    });
  const places = (body: string) =>
    [...body.matchAll(/class="position[^"]*">(\d+)</g)].map((match) => Number(match[1]));

  it('shows everyone beside the lanes, with who drives now', () => {
    const body = html(practice(), null);
    expect(body).toContain(t('meeting.standings'));
    expect(body.split(`>${t('practice.driving')}<`)).toHaveLength(3);
    // The lanes with their places among everyone, then everyone.
    expect(places(body)).toEqual([3, 2, 1, 2, 3]);
  });

  it('lets race control change who drives until the time is up', () => {
    const changing = `<th>${t('setup.car')}</th>`;
    expect(html(practice(), 'race_control')).toContain(changing);
    expect(html(practice({ state: 'paused' }), 'race_control')).toContain(changing);
    expect(html(practice({ elapsed_ms: 600_000 }), 'race_control')).not.toContain(changing);
    expect(html(practice({ state: 'over' }), 'race_control')).not.toContain(changing);
    expect(html(practice(), null)).not.toContain(changing);
    expect(html(snapshot(), 'race_control')).not.toContain(changing);
  });
});

describe('the form beside the standings', () => {
  const form = (kind: 'penalty' | 'correction', shown = snapshot()) =>
    render(RaceFormPanel, {
      props: {
        form: raceForm(kind, 1, shown),
        snapshot: shown,
        rules,
        name: 'Bert',
        send: () => {},
        onclose: () => {},
        t,
      },
    }).body;

  it('gives a penalty to its driver without a choice', () => {
    const body = form('penalty');
    expect(body).toContain(t('race.penalty_for', { name: 'Bert' }));
    expect(body).toContain('Cutting the track');
    expect(body).toContain(t('penalties.give'));
    expect(body).toContain(t('action.cancel'));
    expect(body).not.toContain('combobox');
  });

  it('shows the last laps of its driver for a correction', () => {
    const body = form('correction');
    expect(body).toContain(t('race.correction_for', { name: 'Bert' }));
    expect(body).toContain('6.100 · 6.000');
    expect(body).not.toContain('combobox');
  });

  it('names the heat it goes to', () => {
    expect(form('penalty', snapshot({ meeting: meeting() }))).toContain('Heat 1');
  });
});
