import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import HeatPlan from './HeatPlan.svelte';
import LaneSetup from './LaneSetup.svelte';
import MeetingSetup from './MeetingSetup.svelte';
import type { Car, Driver } from './lib/api';
import { translate, type MessageKey, type Params } from './lib/i18n';
import type { FieldEntry, Meeting, Snapshot } from './lib/protocol';
import { driverRef } from './lib/testDrivers';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);
const send = () => {};
const enter = () => Promise.resolve(null);

const [anna, bert, cleo] = ['Anna', 'Bert', 'Cleo'].map((name, id) => driverRef(id + 1, name));
const car = { id: 7, name: 'Red Comet', scale: null, photo: null };
const roster = {
  drivers: [anna, bert, cleo] as unknown as Driver[],
  teams: [],
  cars: [car] as unknown as Car[],
};

const lane = (more: object = {}) => ({
  name: null,
  color: '#ff0000',
  driver: null,
  drivers: [],
  team: null,
  car: null,
  ...more,
});

const snapshot = (more: object = {}) =>
  ({
    state: 'setup',
    track: {
      lanes: [
        lane({ driver: anna, car }),
        lane({
          driver: bert,
          drivers: [bert, cleo],
          team: { id: 4, name: 'Night Owls' },
        }),
        lane(),
      ],
    },
    standings: [],
    meeting: null,
    ...more,
  }) as unknown as Snapshot;

const entry = (driver: typeof anna, lane: number | null, more: object = {}) =>
  ({ driver, lane, car: null, team: null, drivers: [], ...more }) as unknown as FieldEntry;
/** The list of `snapshot`: nobody waits. */
const onLanes = [
  entry(anna, 0, { car }),
  entry(bert, 1, { team: { id: 4, name: 'Night Owls' }, drivers: [bert, cleo] }),
];

const ready = { lanes: [0, 1], ready: [0], required: false };

describe('the lanes in setup', () => {
  const html = (shown: Snapshot, canMark = true, choose = true, field = onLanes) =>
    render(LaneSetup, {
      props: {
        snapshot: shown,
        field,
        roster: choose ? roster : null,
        canMark,
        enter,
        resync: '',
        send,
        t,
      },
    }).body;

  it('have a button in the row that turns ready over', () => {
    const body = html(snapshot({ ready }));
    expect(body).toContain('Ready to start: 1 of 2');
    expect(body).toContain(`aria-label="Lane 1: ${t('ready.ready')}. ${t('ready.mark_waiting')}"`);
    expect(body).toContain(`aria-label="Lane 2: ${t('ready.waiting')}. ${t('ready.mark_ready')}"`);
    expect(body).not.toContain('aria-label="Lane 3: Ready');
  });

  it('have no ready column while no lane is asked', () => {
    const body = html(snapshot());
    expect(body).not.toContain('class="ready');
    expect(body).not.toContain(t('ready.mark_ready'));
  });

  it('offer to add a driver only by a button, on lanes with one', () => {
    const body = html(snapshot());
    const add = (name: string) => `aria-label="${name}: ${t('setup.add_driver')}"`;
    expect(body).toContain(add('Lane 1'));
    expect(body).not.toContain(add('Lane 3'));
    expect(body).toContain('aria-expanded="false"');
    // The field itself is not there yet, the drivers of a team are.
    expect(body).not.toContain(`placeholder="${t('setup.add_driver')}"`);
    expect(body).toMatch(/<ol class="crew[^]*Bert[^]*Cleo[^]*<\/ol>/);
  });

  it('show the start gaps of a pursuit race', () => {
    const body = html(
      snapshot({
        pursuit_preview: [
          { lane: 0, gap_ms: 0, best_ms: 4_012 },
          { lane: 1, gap_ms: 1_420, best_ms: null },
        ],
      }),
    );
    expect(body).toContain(t('results.start_gap'));
    expect(body).toContain(t('pursuit.first_green'));
    expect(body).toContain('4.012');
    expect(body).toContain('+1.420');
    expect(body).toContain(t('pursuit.no_time'));
    expect(html(snapshot())).not.toContain(t('results.start_gap'));
  });

  it('are followed by those who wait for one, to put on a free lane', () => {
    const dora = driverRef(4, 'Dora');
    const body = html(snapshot(), true, true, [...onLanes, entry(dora, null)]);
    expect(body).toMatch(new RegExp(`${t('field.waiting')}[^]*Dora`));
    expect(body).toContain(t('field.to_lane', { name: 'Dora', lane: 'Lane 3' }));
    expect(body).toContain(t('meeting.remove'));
    const full = [...onLanes, entry(driverRef(5, 'Emil'), 2), entry(dora, null)];
    expect(html(snapshot(), true, true, full)).not.toContain('put on Lane');
    expect(html(snapshot())).not.toContain(t('field.waiting'));
    const read = html(snapshot(), false, false, full);
    expect(read).toContain('Dora');
    expect(read).not.toMatch(/<input|<button/);
  });

  it('change who drives while a practice is driven', () => {
    const dora = driverRef(4, 'Dora');
    const body = render(LaneSetup, {
      props: {
        snapshot: snapshot({ state: 'running', kind: 'practice' }),
        field: [...onLanes, entry(dora, null)],
        roster,
        canMark: false,
        enter,
        driving: true,
        resync: '',
        send,
        t,
      },
    }).body;
    // Every lane for who waits, the free one first to see.
    expect(body).toContain('aria-label="Dora: put on Lane 1, Anna then waits"');
    expect(body).toContain('aria-label="Dora: put on Lane 2, Night Owls then waits"');
    expect(body).toMatch(/class="to-lane[^"]* primary"[^>]*aria-label="Dora: put on Lane 3"/);
    expect(body).toContain('aria-label="Anna: take off Lane 1"');
    // Teams stay as they are, and nobody empties the list by mistake.
    expect(body).toContain('Bert, Cleo');
    expect(body).not.toContain(t('setup.add_driver'));
    expect(body).not.toContain(t('field.clear'));
    expect(body).toContain(`placeholder="${t('field.add')}"`);
  });

  it('have the line that adds to the list', () => {
    const body = html(snapshot());
    expect(body).toContain(`placeholder="${t('field.add')}"`);
    expect(body).toContain(t('field.add_club'));
    expect(body).toContain(`aria-label="${t('field.clear')}"`);
    expect(html(snapshot(), true, true, [])).not.toContain(t('field.clear'));
  });

  it('tell who may not choose who drives which car and who is ready', () => {
    const body = html(snapshot({ ready }), false, false);
    for (const text of ['Anna', 'Red Comet', 'Night Owls', 'Bert, Cleo', t('ready.waiting')]) {
      expect(body).toContain(text);
    }
    expect(body).not.toContain('<input');
    expect(body).not.toContain(t('ready.mark_ready'));
    expect(body).not.toContain(t('setup.add_driver'));
  });
});

describe('a race in heats in setup', () => {
  const entrant = (driver: typeof anna) => ({ driver, car: null, team: null, drivers: [] });
  const heat = (...drivers: number[]) => ({
    round: 'heats',
    driven: false,
    seats: drivers.map((driver, index) => ({ lane: index, driver, fuel: null })),
  });
  const meeting = (more: object = {}) =>
    ({
      order: 'manual',
      qualifying_result: false,
      entrants: [entrant(anna), entrant(bert)],
      heats: [heat(1, 2), heat(2, 1)],
      current_heat: null,
      bracket: null,
      ...more,
    }) as unknown as Meeting;
  const plan = (shown: Meeting, canMark: boolean, asked: typeof ready | undefined = ready) =>
    render(HeatPlan, {
      props: {
        meeting: shown,
        snapshot: snapshot({ ready: asked }),
        canMark,
        send,
        t,
      },
    }).body;

  it('says at the first heat, which is next, who is ready', () => {
    const body = plan(meeting(), true);
    expect(body.match(/class="heat heat-next/g)).toHaveLength(1);
    expect(body).toMatch(/Heat 1[^]*heat-planned[^]*Heat 2/);
    // Two seats of one heat, though both heats have these lanes.
    expect(body.match(/<button[^>]*aria-label="Lane/g)).toHaveLength(2);
    expect(body).toContain('Ready to start: 1 of 2');
  });

  it('gives no button to who may not mark lanes ready', () => {
    const body = plan(meeting(), false);
    expect(body).toContain(t('ready.waiting'));
    expect(body).not.toContain('aria-label="Lane');
  });

  it('folds the plan below a bracket unless it tells who is ready', () => {
    const bracket = meeting({ bracket: {} });
    expect(plan(bracket, true, { lanes: [], ready: [], required: false })).toMatch(
      /<details class="fold[^"]*">/,
    );
    expect(plan(bracket, true)).toMatch(/<details class="fold[^"]*" open/);
    expect(plan(meeting(), true)).not.toContain('<details');
  });

  const listed = [entry(anna, 0), entry(bert, 1)];

  it('lists its drivers, to change only for who may', () => {
    const list = (choose: boolean) =>
      render(MeetingSetup, {
        props: {
          meeting: meeting(),
          field: listed,
          roster: choose ? roster : null,
          enter,
          send,
          t,
        },
      }).body;
    expect(list(true)).toContain(t('meeting.move_down'));
    expect(list(true)).toContain(t('field.add'));
    const read = list(false);
    expect(read).toMatch(/Anna[^]*Bert/);
    expect(read).not.toMatch(/<input|<button|<select/);
  });

  it('marks guests for race control, and takes them with nobody to choose', () => {
    const list = (drivers: Driver[] | null) =>
      render(MeetingSetup, {
        props: {
          meeting: meeting(),
          field: listed,
          roster: drivers && { ...roster, drivers },
          enter,
          send,
          t,
        },
      }).body;
    const guest = roster.drivers.map((driver) => ({ ...driver, guest: driver.id === 1 }));
    expect(list(guest).split(`class="tag"`)).toHaveLength(2);
    expect(list(null)).not.toContain(`class="tag"`);
    expect(list([])).toContain(t('field.add'));
  });
});
