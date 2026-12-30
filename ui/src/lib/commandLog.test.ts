import { describe, expect, it } from 'vitest';
import type { CommandLogEntry, CommandLogPage, LoggedCommand } from './api';
import {
  commandDetail,
  commandAction,
  commandRun,
  commandSubject,
  deletedResults,
  deletesMore,
  giverText,
  mergeLatest,
} from './commandLog';
import { translate } from './i18n';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

function command(change: Partial<LoggedCommand> = {}): LoggedCommand {
  return {
    by: { name: 'Anna' },
    action: 'start',
    run: {
      id: 'run-a',
      result: null,
      kind: 'race',
      mini: false,
      heat: null,
      started_at: null,
      track: 'Home',
      race_profile: 'Ten laps',
      name: null,
    },
    lane: null,
    driver: null,
    team: null,
    penalty: null,
    correction: null,
    button: null,
    ...change,
  };
}

const entry = (id: number, change?: Partial<LoggedCommand>): CommandLogEntry => ({
  id,
  at: id,
  command: command(change),
});
const page = (ids: number[], older: number | null = null): CommandLogPage => ({
  entries: ids.map((id) => entry(id)),
  older,
});

describe('giverText', () => {
  it('names the user, marks a token and is empty without a login', () => {
    expect(giverText({ name: 'Anna' }, t)).toBe('Anna');
    expect(giverText({ name: 'Bot', token: true }, t)).toBe('Bot (API token)');
    expect(giverText(null, t)).toBe('');
    expect(giverText(undefined, t)).toBe('');
  });
});

describe('commandRun', () => {
  it('says what was run, with the heat', () => {
    const run = command().run;
    expect(commandRun(run, t)).toBe('Race · Ten laps');
    expect(commandRun({ ...run, kind: 'meeting', heat: 2 }, t)).toBe(
      'Race in heats: heat 2 · Ten laps',
    );
    expect(commandRun({ ...run, kind: 'meeting' }, t)).toBe('Race in heats: overall · Ten laps');
    expect(commandRun({ ...run, mini: true, race_profile: '' }, t)).toBe('Mini race');
  });

  it('says which run of a qualifying it was', () => {
    const run = { ...command().run, kind: 'qualifying' as const, heat: 2 };
    expect(commandRun(run, t)).toBe('Qualifying: run 2 · Ten laps');
    expect(commandRun({ ...run, name: 'Club race' }, t)).toBe(
      'Club race · Qualifying: run 2 · Ten laps',
    );
    expect(commandAction(command({ action: 'discard_heat', run }), t)).toBe(
      'Discarded the group or run',
    );
    expect(commandAction(command({ action: 'discard_heat' }), t)).toBe('Discarded the heat');
  });

  it('puts the name of the run first', () => {
    const run = { ...command().run, name: 'Club race' };
    expect(commandRun(run, t)).toBe('Club race · Race · Ten laps');
    expect(commandRun({ ...run, kind: 'meeting', heat: 2 }, t)).toBe(
      'Club race · Heat 2 · Ten laps',
    );
    expect(commandRun({ ...run, mini: true, race_profile: '' }, t)).toBe('Club race · Mini race');
  });
});

describe('commandSubject', () => {
  it('names lane and driver or team, as far as there are', () => {
    expect(commandSubject(command(), t)).toBe('');
    expect(commandSubject(command({ lane: 2, driver: 'Mia' }), t)).toBe('Lane 2 · Mia');
    expect(commandSubject(command({ lane: 2, team: 'Reds', driver: 'Mia' }), t)).toBe(
      'Lane 2 · Reds · Mia',
    );
    expect(commandSubject(command({ driver: 'Mia' }), t)).toBe('Mia');
  });
});

describe('commandDetail', () => {
  it('tells the penalty with what it was for, or the correction', () => {
    expect(commandDetail(command(), t)).toBe('');
    const penalty = { kind: 'time', time_ms: 5_000 } as const;
    expect(commandDetail(command({ penalty: { penalty, name: null } }), t)).toBe(
      '5 seconds time penalty',
    );
    expect(commandDetail(command({ penalty: { penalty, name: 'Cutting' } }), t)).toBe(
      '5 seconds time penalty (Cutting)',
    );
    expect(commandDetail(command({ correction: { kind: 'remove_lap', lap: 3 } }), t)).toBe(
      'lap 3 struck',
    );
  });
});

describe('mergeLatest', () => {
  it('puts new entries before those loaded and keeps how far back they go', () => {
    const merged = mergeLatest(page([3, 2, 1], 1), page([5, 4, 3], 3));
    expect(merged.entries.map((e) => e.id)).toEqual([5, 4, 3, 2, 1]);
    expect(merged.older).toBe(1);
  });

  it('starts afresh when entries between them are missing', () => {
    const merged = mergeLatest(page([3, 2], 2), page([9, 8], 8));
    expect(merged.entries.map((e) => e.id)).toEqual([9, 8]);
    expect(merged.older).toBe(8);
  });

  it('drops entries the service no longer has', () => {
    expect(mergeLatest(page([3, 2, 1]), page([4, 3])).entries.map((e) => e.id)).toEqual([4, 3]);
  });
});

describe('deletedResults', () => {
  it('lists the results deleted, so that nothing links to them', () => {
    const run = { ...command().run, result: 7 };
    expect([
      ...deletedResults([entry(1, { run }), entry(2, { run, action: 'delete_result' })]),
    ]).toEqual([7]);
    expect(deletedResults([entry(1, { run })]).size).toBe(0);
  });
});

describe('deletesMore', () => {
  it('holds when entries are kept for a shorter time than before', () => {
    expect(deletesMore(null, 30)).toBe(true);
    expect(deletesMore(60, 30)).toBe(true);
    expect(deletesMore(30, 60)).toBe(false);
    expect(deletesMore(30, 30)).toBe(false);
    expect(deletesMore(30, null)).toBe(false);
    expect(deletesMore(null, null)).toBe(false);
  });
});
