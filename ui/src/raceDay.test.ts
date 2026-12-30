import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import EntrantsFields from './EntrantsFields.svelte';
import PlanFields from './PlanFields.svelte';
import type { Api, Car, Driver, Team } from './lib/api';
import { translate, type MessageKey, type Params } from './lib/i18n';
import type { Profile, RaceFile } from './lib/profiles';
import { RosterChoice } from './lib/rosterChoice.svelte';
import { driverRef } from './lib/testDrivers';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const choice = new RosterChoice({} as Api, t, String);
choice.roster = {
  drivers: ['Anna', 'Bert', 'Cleo'].map((name, id) => ({
    ...driverRef(id + 1, name),
    guest: false,
  })) as unknown as Driver[],
  teams: [{ id: 4, name: 'Night Owls', members: [2, 3] }] as unknown as Team[],
  cars: [{ id: 7, name: 'Red Comet' }] as unknown as Car[],
};
const owls = { driver: 2, car: null, team: 4, co_drivers: [3] };

const html = (props: object) =>
  render(EntrantsFields, {
    props: { list: [{ driver: 1, car: 7 }, owls], choice, empty: 'nobody', t, ...props },
  }).body;
const ticked = (body: string, name: string) =>
  new RegExp(`<input[^>]*checked[^>]*aria-label="${name} is there"`).test(body);

describe('the list of drivers of a form', () => {
  it('ticks who is there, a team by each of its drivers', () => {
    const body = html({ absent: [1, 3], planned: [1, 2] });
    expect(ticked(body, 'Anna')).toBe(false);
    expect(ticked(body, 'Night Owls')).toBe(true);
    expect(body.match(/type="checkbox"/g)).toHaveLength(4);
    // Who is planned stays in the list.
    expect(body).not.toContain(`aria-label="${t('meeting.remove')}"`);
    expect(html({ absent: [], planned: [1] })).toContain(`aria-label="${t('meeting.remove')}"`);
  });

  it('has no ticks where it is the list itself', () => {
    const body = html({});
    expect(body).not.toContain('type="checkbox"');
    expect(body).toContain('Bert, Cleo');
    expect(html({ list: [] })).toContain('nobody');
  });

  it('offers only what the series takes', () => {
    expect(html({})).toContain(`placeholder="${t('field.add')}"`);
    expect(html({ only: 'drivers' })).toContain(`placeholder="${t('setup.add_driver')}"`);
    const teams = html({ only: 'teams' });
    expect(teams).toContain(`placeholder="${t('field.add_team')}"`);
    expect(teams).not.toContain(t('field.add_club'));
  });
});

describe('the plan of a form', () => {
  const races = [{ id: 'sprint', profile: { name: 'Sprint' } }] as unknown as Profile<RaceFile>[];

  it('marks a race profile that is gone and keeps naming it', () => {
    const sections = [
      { kind: 'practice' as const, race_profile: 'sprint' },
      { kind: 'race' as const, race_profile: 'gone' },
    ];
    const body = render(PlanFields, { props: { sections, races, t } }).body;
    expect(body.match(/aria-invalid="true"/g)).toHaveLength(1);
    expect(body).toContain('value="gone"');
    expect(body).not.toContain(t('race_day.take_plan'));
  });
});
