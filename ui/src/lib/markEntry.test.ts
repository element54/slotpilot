import { render } from 'svelte/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import EndRaceDialog from '../EndRaceDialog.svelte';
import HeatPlan from '../HeatPlan.svelte';
import MarksForm from '../MarksForm.svelte';
import { translate } from './i18n';
import {
  marksByLane,
  metreLapFields,
  openMetreLapFields,
  positionFields,
  positionMessages,
  startText,
} from './markEntry';
import type { Meeting, Snapshot } from './protocol';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const NAMES = ['Anna', 'Bert', 'Cleo'];
const driver = (id: number) => ({ id, name: NAMES[id - 1], short_name: NAMES[id - 1] });
const seat = (lane: number, id: number, more: object = {}) => ({
  lane,
  driver: id,
  fuel: null,
  metre_lap: 'position',
  ...more,
});

/** Three drivers on two lanes after heat 1, in which Anna and Bert drove:
 * Anna's car stands at 47, Bert's was not noted. Heat 2 is next. */
const meeting = (more: object = {}) =>
  ({
    entrants: [1, 2, 3].map((id) => ({ driver: driver(id), car: null, team: null, drivers: [] })),
    heats: [
      { round: 'heats', driven: true, seats: [seat(0, 1, { position: 47 }), seat(1, 2)] },
      {
        round: 'heats',
        driven: false,
        seats: [
          seat(0, 3),
          seat(1, 1, { metre_lap: 'owed', starts_within_lap: true, start_position: 47 }),
        ],
      },
      {
        round: 'heats',
        driven: false,
        seats: [
          seat(0, 2, { metre_lap: 'owed', starts_within_lap: true }),
          seat(1, 3, { metre_lap: 'owed' }),
        ],
      },
    ],
    current_heat: 1,
    shown_heat: 0,
    standings: [
      { driver: 1, laps: 12 },
      { driver: 2, laps: 1 },
    ],
    rounds: [],
    open_metre_laps: [
      { driver: 1, position: 47, outdated: true },
      { driver: 2, outdated: false },
    ],
    ...more,
  }) as unknown as Meeting;

const snapshot = (more: object = {}) =>
  ({
    kind: 'race',
    state: 'between_runs',
    meeting: meeting(),
    track: {
      lanes: [
        { name: null, color: '#f00', driver: driver(3) },
        { name: null, color: '#00f', driver: driver(1) },
      ],
      marks_per_lap: 100,
    },
    standings: [],
    ...more,
  }) as unknown as Snapshot;

const text = (body: string) => body.replace(/<!--.*?-->|<[^>]*>/g, ' ').replace(/\s+/g, ' ');

describe('the metre laps once the time is up', () => {
  it('are owed after the last heat, the others only say where the car stands', () => {
    const { owed, positions } = metreLapFields(snapshot({ state: 'metre_laps' }), t);
    expect(owed.map((field) => [field.lane, field.detail])).toEqual([[1, 'Anna']]);
    expect(positions.map((field) => [field.lane, field.detail])).toEqual([[0, 'Cleo']]);
    // The marks go out by lane, whichever stands first.
    expect(marksByLane([...owed, ...positions], [5, null], 2)).toEqual([null, 5]);
    expect(marksByLane(owed, [5], 3)).toEqual([null, 5, null]);
  });

  it('are owed on every lane of a race of one run', () => {
    const { owed, positions } = metreLapFields(snapshot({ meeting: null }), t);
    expect(owed.map((field) => field.lane)).toEqual([0, 1]);
    expect(positions).toEqual([]);
  });
});

describe('the positions between the heats', () => {
  it('are those of the drivers who drive on from there', () => {
    const fields = positionFields(snapshot(), t);
    expect(fields.map(({ heat, lane, name, initial }) => [heat, lane, name, initial])).toEqual([
      [0, 0, 'Anna', 47],
      [0, 1, 'Bert', null],
    ]);
    expect(positionFields(snapshot({ state: 'running' }), t)).toEqual([]);
    expect(positionFields(snapshot({ meeting: null }), t)).toEqual([]);
  });

  it('stay open for a driver who sits out, not for one who drove on', () => {
    const heats = structuredClone(meeting().heats);
    heats[1].driven = true;
    const fields = positionFields(snapshot({ meeting: meeting({ heats, current_heat: 2 }) }), t);
    expect(fields.map((field) => [field.heat, field.name])).toEqual([
      [0, 'Bert'],
      [1, 'Cleo'],
    ]);
  });

  it('are sent for the heats with a change, with what the other lanes have', () => {
    const fields = positionFields(snapshot(), t);
    expect(positionMessages(meeting(), fields, [47, null])).toEqual([]);
    expect(positionMessages(meeting(), fields, [47, 12])).toEqual([
      { type: 'note_positions', heat: 0, marks: [47, 12] },
    ]);
    expect(positionMessages(meeting(), fields, [null, null])).toEqual([
      { type: 'note_positions', heat: 0, marks: [null, null] },
    ]);
    // Bert alone is asked for: Anna's note stays.
    expect(positionMessages(meeting(), fields.slice(1), [3])).toEqual([
      { type: 'note_positions', heat: 0, marks: [47, 3] },
    ]);
  });

  it('show in the heat plan where the next heat starts', () => {
    expect(startText({ starts_within_lap: true, start_position: 0 }, t)).toBe('Starts at 0');
    expect(startText({ starts_within_lap: true }, t)).toBe('Starts where the car stands');
    expect(startText({}, t)).toBeNull();
    const { body } = render(HeatPlan, {
      props: { meeting: meeting(), snapshot: snapshot(), canMark: false, send: () => {}, t },
    });
    expect(text(body)).toMatch(/Heat 2 next .*Cleo .*Anna Starts at 47 .*Heat 3/);
    expect(text(body)).toMatch(/Heat 3 .*Bert Starts where the car stands .*Cleo/);
  });
});

describe('the form for marks', () => {
  const form = (props: object) =>
    render(MarksForm, {
      props: { fields: [], perLap: 100, confirmLabel: 'OK', onconfirm: () => {}, t, ...props },
    }).body;
  const field = (more: object = {}) => ({
    key: 'a',
    name: 'Lane 1',
    detail: 'Anna',
    initial: null,
    ...more,
  });

  it('tells what counts from what is optional', () => {
    const body = form({
      fields: [field()],
      optional: [field({ key: 'b', detail: 'Bert' })],
      optionalTitle: t('metre_lap.positions'),
    });
    expect(body).toContain('aria-label="Metre lap (marks) – Lane 1 · Anna"');
    expect(body).toContain('aria-label="Position of the car (marks), optional – Lane 1 · Bert"');
    expect(text(body)).toContain('Start of the next heat: optional, does not count');
    expect(body).not.toContain('disabled');
  });

  it('starts with what was noted, and has nothing to confirm before a change', () => {
    const body = form({ optional: [field({ initial: 47 })], onlyChanges: true });
    expect(body).toContain('value="47"');
    expect(body).toMatch(/<button[^>]* disabled/);
  });

  it('refuses a mark the track does not have', () => {
    const body = form({ fields: [field({ initial: 100 })] });
    expect(body).toContain('aria-invalid="true"');
    expect(text(body)).toContain('the largest is 99');
    expect(body).toMatch(/<button[^>]* disabled/);
  });
});

describe('ending a race early', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('asks for every metre lap missing, with the last position', () => {
    const fields = openMetreLapFields(snapshot(), t);
    expect(fields.map(({ driver, detail, initial }) => [driver, detail, initial])).toEqual([
      [1, '12 laps', 47],
      [2, '1 lap', null],
    ]);
    expect(openMetreLapFields(snapshot({ meeting: null }), t)).toEqual([]);
  });

  it('asks for the lanes of a race of one run without one', () => {
    const race = snapshot({ meeting: null, state: 'running', open_metre_lap_lanes: [1] });
    expect(openMetreLapFields(race, t)).toMatchObject([{ lane: 1, detail: 'Anna', initial: null }]);
    vi.stubGlobal('document', { activeElement: null });
    const { body } = render(EndRaceDialog, {
      props: { snapshot: race, onanswer: () => {}, t },
    });
    expect(body).toContain(t('end_metre_laps.text_race'));
    expect(body).toContain(t('end_metre_laps.running_race'));
    // No heats there.
    expect(body).not.toContain(t('end_metre_laps.text'));
  });

  it('marks a position from before the last heat, and says that the heat runs', () => {
    // The dialog remembers what had the focus.
    vi.stubGlobal('document', { activeElement: null });
    const dialog = (state: string) =>
      render(EndRaceDialog, { props: { snapshot: snapshot({ state }), onanswer: () => {}, t } })
        .body;
    const paused = dialog('paused');
    expect(text(paused).match(/Outdated/g)).toHaveLength(1);
    expect(paused).toMatch(/aria-describedby="[^"]*-1"/);
    expect(paused).not.toContain(t('end_metre_laps.running'));
    expect(dialog('running')).toContain(t('end_metre_laps.running'));
  });
});
