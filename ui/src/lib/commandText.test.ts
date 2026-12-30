import { describe, expect, it } from 'vitest';
import { commandLines, commandText, verbLine, wholeName } from './commandText';
import { translate } from './i18n';
import type { RaceCommand, RaceStatus, SessionKind, Snapshot } from './protocol';
import { driverRef } from './testDrivers';

const en: Parameters<typeof commandText>[2] = (key, params) => translate('en', key, params);
const de: Parameters<typeof commandText>[2] = (key, params) => translate('de', key, params);

const people = ['Mia Lindqvist', 'Jonas Brandt', 'Jonas Keller'].map((name, i) => ({
  driver: driverRef(i + 1, name),
  team: null as { id: number; name: string } | null,
  car: null,
}));

const snapshot = (kind: SessionKind, more: object = {}) =>
  ({
    kind,
    state: 'running',
    meeting: null,
    qualifying: { lane: null, run: [] },
    start_lights: null,
    track: { lanes: people.map(({ driver }) => ({ driver })) },
    ...more,
  }) as unknown as Snapshot;

const heats = (current_heat: number, rounds = ['heats', 'heats', 'final'], state = 'running') =>
  snapshot('race', {
    state,
    meeting: { current_heat, heats: rounds.map((round) => ({ round, seats: [], driven: false })) },
  });

const turns = (lane: number | null, current_run: number, entrants = people, state = 'running') =>
  snapshot('qualifying', {
    state,
    qualifying: {
      lane,
      run: [],
      plan: {
        entrants,
        runs: people.map(({ driver }) => ({ seats: [{ lane: 0, driver: driver.id }] })),
        current_run,
      },
    },
  });

const texts = (now: Snapshot, ...commands: RaceCommand[]) =>
  commands.map((command) => [commandText(command, now, en), commandText(command, now, de)]);

describe("the text of race control's buttons", () => {
  it('names what the whole is, where it has no parts', () => {
    const kinds = ['race', 'qualifying', 'practice', 'mini'] as const;
    expect(kinds.map((kind) => texts(snapshot(kind), 'end')[0])).toEqual([
      ['End race', 'Rennen beenden'],
      ['End qualifying', 'Qualifying beenden'],
      ['End practice', 'Training beenden'],
      ['End mini race', 'Mini-Rennen beenden'],
    ]);
    expect(texts(snapshot('race'), 'restart', 'discard')).toEqual([
      ['Restart race', 'Rennen neu starten'],
      ['Discard race', 'Rennen verwerfen'],
    ]);
  });

  it('names the heat under way with its number, and the whole race as whole', () => {
    expect(texts(heats(1), 'end_run', 'discard_heat', 'end', 'restart', 'discard')).toEqual([
      ['End heat 2', 'Lauf 2 beenden'],
      ['Discard heat 2', 'Lauf 2 verwerfen'],
      ['End whole race', 'Ganzes Rennen beenden'],
      ['Restart whole race', 'Ganzes Rennen neu starten'],
      ['Discard whole race', 'Ganzes Rennen verwerfen'],
    ]);
  });

  it('names the next heat, a final as the plan does', () => {
    const between = (index: number, rounds?: string[]) =>
      texts(heats(index, rounds, 'between_runs'), 'start')[0];
    expect(between(1)).toEqual(['Start heat 2', 'Lauf 2 starten']);
    expect(between(2)).toEqual(['Start final', 'Finale starten']);
    expect(between(2, ['heats', 'final', 'final'])).toEqual(['Start final 2', 'Finale 2 starten']);
  });

  it('names the group of a qualifying', () => {
    expect(texts(turns(null, 0), 'end_run', 'discard_heat', 'end')).toEqual([
      ['End group 1', 'Gruppe 1 beenden'],
      ['Discard group 1', 'Gruppe 1 verwerfen'],
      ['End whole qualifying', 'Ganzes Qualifying beenden'],
    ]);
    expect(texts(turns(null, 1, people, 'between_runs'), 'start')).toEqual([
      ['Start group 2', 'Gruppe 2 starten'],
    ]);
  });

  it('names who drives one at a time, in full where the first name is not enough', () => {
    expect(texts(turns(0, 0), 'end_run', 'discard_heat')).toEqual([
      ["End Mia's run", 'Lauf von Mia beenden'],
      ["Discard Mia's run", 'Lauf von Mia verwerfen'],
    ]);
    expect(texts(turns(0, 1), 'end_run')[0][0]).toBe("End Jonas Brandt's run");
    const team = [{ ...people[0], team: { id: 4, name: 'Blue Team' } }, ...people.slice(1)];
    expect(texts(turns(0, 0, team), 'end_run')[0][0]).toBe("End Blue Team's run");
  });

  it('names them too where each has a lane of their own', () => {
    const alone = (state: RaceStatus) =>
      snapshot('qualifying', { state, qualifying: { lane: 2, run: [0] } });
    expect(texts(alone('running'), 'end_run', 'end')).toEqual([
      ["End Mia's run", 'Lauf von Mia beenden'],
      ['End whole qualifying', 'Ganzes Qualifying beenden'],
    ]);
    expect(texts(alone('between_runs'), 'start')[0][0]).toBe("Start Mia's run");
  });

  it('breaks between what is done and what to, so that the buttons stay narrow', () => {
    expect(commandLines('end', heats(1), de)).toEqual(['Ganzes Rennen', 'beenden']);
    expect(commandLines('end_run', heats(1), en)).toEqual(['End', 'heat 2']);
    expect(commandLines('resume', heats(1), de)).toEqual(['Fortsetzen']);
  });

  it('says that the end keeps the result beside what is done', () => {
    for (const t of [en, de]) {
      const lines = commandLines('end', heats(1), t);
      expect(['End', 'beenden']).toContain(lines[verbLine(lines, heats(1), t)]);
    }
  });

  it('keeps those that act on no part', () => {
    expect(texts(heats(0, undefined, 'setup'), 'start')[0]).toEqual(['Start', 'Start']);
    expect(texts(heats(0), 'pause', 'resume')).toEqual([
      ['Pause', 'Pause'],
      ['Resume', 'Fortsetzen'],
    ]);
    expect(texts(snapshot('race', { state: 'over' }), 'back_to_setup')[0]).toEqual([
      'Set up next',
      'Nächstes einrichten',
    ]);
  });

  it('calls the pause calling the start off while the lights count down', () => {
    const lights = { start_lights: { counting: true } };
    expect(texts(snapshot('race', { state: 'setup', ...lights }), 'pause')[0]).toEqual([
      'Call off start',
      'Start abbrechen',
    ]);
  });

  it('says what the questions are about in the same words', () => {
    expect(wholeName(heats(0), en)).toBe('whole race');
    expect(wholeName(snapshot('race'), de)).toBe('Rennen');
  });
});
