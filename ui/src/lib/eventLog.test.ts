import { describe, expect, it } from 'vitest';
import type { PassStatus, ResultEvent } from './api';
import {
  LOG_GROUPS,
  filterLog,
  formatLogClock,
  isCounted,
  logGroup,
  logDevices,
  logLanes,
  resultFromSearch,
  logUrl,
  passDetail,
  printedEvents,
} from './eventLog';
import { translate } from './i18n';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

function event(kind: ResultEvent['kind'], at_s: number, lane: number | null = null): ResultEvent {
  return { kind, at_s, lap: 1, lane, time_s: null, duration_s: null, position: null };
}

function pass(
  at_s: number,
  lane: number,
  status: PassStatus,
  time_s: number | null = null,
): ResultEvent {
  return { ...event('pass', at_s, lane), pass: status, time_s };
}

describe('logGroup', () => {
  it('puts every kind in a group of the filter', () => {
    expect(logGroup('pass')).toBe('passes');
    expect(logGroup('sensor_bounce')).toBe('passes');
    expect(logGroup('sector')).toBe('passes');
    expect(logGroup('start')).toBe('control');
    expect(logGroup('pause')).toBe('control');
    expect(logGroup('chaos')).toBe('chaos');
    expect(logGroup('connection_restored')).toBe('chaos');
    expect(logGroup('connection_interrupted')).toBe('chaos');
    expect(logGroup('countdown')).toBe('lights');
    expect(logGroup('false_start')).toBe('lights');
    expect(logGroup('power_off')).toBe('power');
    expect(logGroup('refuel')).toBe('fuel');
    expect(logGroup('refuel_enter')).toBe('fuel');
    expect(logGroup('refuel_exit')).toBe('fuel');
    expect(logGroup('fastest_lap')).toBe('race');
    expect(logGroup('track_record')).toBe('race');
    expect(logGroup('penalty')).toBe('penalties');
    expect(logGroup('stop_and_go_replaced')).toBe('penalties');
    expect(logGroup('correction_revoked')).toBe('corrections');
    expect(logGroup('chaos_off')).toBe('chaos');
  });

  it('lists the groups in the order of the filter', () => {
    expect(LOG_GROUPS).toEqual([
      'passes',
      'control',
      'penalties',
      'corrections',
      'chaos',
      'lights',
      'power',
      'fuel',
      'tires',
      'timing',
      'race',
    ]);
  });

  it('puts the tires and the weather in a group of their own', () => {
    for (const kind of [
      'tires_low',
      'tires_worn',
      'tire_change',
      'rain_warning',
      'rain_start',
      'rain_end',
    ] as const) {
      expect(logGroup(kind)).toBe('tires');
    }
  });
});

describe('isCounted', () => {
  it('tells counted passes from the others', () => {
    expect(['started', 'lap', 'finished', 'penalty'].every((s) => isCounted(s as PassStatus))).toBe(
      true,
    );
    expect(isCounted('too_soon')).toBe(false);
    expect(isCounted('paused')).toBe(false);
    expect(isCounted('before_green')).toBe(false);
  });
});

describe('filterLog', () => {
  const log = [
    event('countdown', -4.2),
    pass(4, 1, 'lap', 4),
    pass(4.1, 1, 'too_soon'),
    pass(4.5, 2, 'lap', 4.5),
    event('chaos', 6, 2),
    event('power_off', 6),
    event('fastest_lap', 8, 2),
  ];
  const all = { groups: [...LOG_GROUPS], lane: null, device: null, uncountedOnly: false };

  it('keeps the chosen groups', () => {
    expect(filterLog(log, { ...all, groups: ['lights', 'power'] }).map((e) => e.kind)).toEqual([
      'countdown',
      'power_off',
    ]);
  });

  it('keeps a lane and the whole race; a chaos button stops every lane', () => {
    expect(filterLog(log, { ...all, lane: 0 }).map((e) => e.at_s)).toEqual([-4.2, 4, 4.1, 6, 6]);
  });

  it('keeps a chaos switch that lanes share for each of them', () => {
    const shared = [{ ...event('chaos_off', 6, 1), lanes: [1, 3] }];
    const kept = [0, 1, 2].map((lane) => filterLog(shared, { ...all, lane }).length);
    expect(kept).toEqual([1, 0, 1]);
    expect(logLanes(shared)).toEqual([0, 2]);
  });

  it('may keep only the passes that were not counted', () => {
    expect(
      filterLog(log, { ...all, uncountedOnly: true }).filter((e) => e.kind === 'pass'),
    ).toEqual([pass(4.1, 1, 'too_soon')]);
  });
});

describe('devices in the log', () => {
  const due = { id: 'due', name: 'Due' };
  const relays = { id: 'relays', name: 'Relay board' };
  const log = [
    event('start', 0),
    { ...event('connection_lost', 3), device: relays },
    { ...event('chaos', 4, 1), device: due },
    { ...event('connection_restored', 5), device: relays },
  ];

  it('lists each device the log names once, in the order it first appears', () => {
    expect(logDevices(log)).toEqual([relays, due]);
    expect(logDevices([event('start', 0)])).toEqual([]);
  });

  it('keeps only the events of a device', () => {
    const filter = { groups: [...LOG_GROUPS], lane: null, device: 'relays', uncountedOnly: false };
    expect(filterLog(log, filter).map((e) => e.at_s)).toEqual([3, 5]);
  });
});

describe('logLanes', () => {
  it('lists the lanes in the log, counted from 0', () => {
    expect(
      logLanes([pass(1, 3, 'lap'), event('start', 0), pass(2, 1, 'lap'), pass(3, 3, 'lap')]),
    ).toEqual([0, 2]);
  });
});

describe('formatLogClock', () => {
  it('shows the race clock to the millisecond, before the start with a minus', () => {
    expect(formatLogClock(4.321)).toBe('00:04.321');
    expect(formatLogClock(65.1)).toBe('01:05.100');
    expect(formatLogClock(-4.2)).toBe('−00:04.200');
    expect(formatLogClock(3_725)).toBe('1:02:05.000');
  });
});

describe('passDetail', () => {
  it('says what became of a pass, with the lap time it counted', () => {
    expect(passDetail(pass(4, 1, 'lap', 4.321), t)).toBe('counted · 4.321');
    expect(passDetail(pass(4.1, 1, 'too_soon'), t)).toBe('not counted: under the minimum lap time');
    expect(passDetail(event('start', 0), t)).toBe('');
  });

  it('says a pass of a pursuit race came before the own green of its lane', () => {
    expect(passDetail(pass(2.4, 2, 'before_green'), t)).toBe('not counted: before its own green');
  });

  it('says a timing point was ignored, reported late by its device', () => {
    const late: ResultEvent = { ...event('sector', 5, 1), sector: 2, pass: 'out_of_order' };
    expect(passDetail(late, t)).toBe('not counted: earlier than the last pass');
    expect(passDetail({ ...late, pass: undefined }, t)).toBe('');
  });
});

describe('printedEvents', () => {
  it('leaves the passes out', () => {
    expect(printedEvents([pass(4, 1, 'lap'), event('pause', 5)]).map((e) => e.kind)).toEqual([
      'pause',
    ]);
  });
});

describe('reaction times in the log', () => {
  it('are race events, printed with the result', () => {
    const reaction = { ...event('reaction', 0.4, 1), time_s: 0.412 };
    expect(logGroup('reaction')).toBe('race');
    expect(printedEvents([pass(0.4, 1, 'started'), reaction])).toEqual([reaction]);
    // The time is in the label, not in a pass's detail.
    expect(passDetail(reaction, t)).toBe('');
  });
});

describe('logUrl', () => {
  it('opens the run under way or a saved result', () => {
    expect(logUrl(null)).toBe('/log');
    expect(logUrl(12)).toBe('/log?result=12');
    expect(resultFromSearch('?result=12')).toBe(12);
    expect(resultFromSearch('')).toBeNull();
    expect(resultFromSearch('?result=x')).toBeNull();
  });
});

describe('refuel points in the log', () => {
  it('say where a car refuelled', () => {
    expect(passDetail({ ...event('refuel', 20, 1), place: 'zone' }, t)).toBe('refuel zone');
    expect(passDetail({ ...event('refuel_enter', 20, 1), place: 'sensor' }, t)).toBe(
      'refuel sensor',
    );
    expect(passDetail({ ...event('refuel', 20, 1), place: 'start_finish' }, t)).toBe(
      'start/finish',
    );
    expect(passDetail(event('refuel', 20, 1), t)).toBe('');
  });

  it('leave out the timing points in print as well', () => {
    expect(printedEvents([event('sector', 1, 1)])).toEqual([]);
  });

  it('are not printed, the stops are', () => {
    const events = [event('refuel_enter', 1, 1), event('refuel', 1, 1), event('refuel_exit', 3, 1)];
    expect(printedEvents(events).map((e) => e.kind)).toEqual(['refuel']);
  });
});
