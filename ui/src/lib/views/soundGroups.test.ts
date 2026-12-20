import { describe, expect, it } from 'vitest';
import { defaultSay, sayKinds, type SayKind } from './say';
import { defaultTones, toneKinds, type ToneKind } from './signals';
import {
  bulkSay,
  bulkTones,
  sayKindOf,
  soundCounts,
  soundGroups,
  switchEvents,
  toneKindOf,
  totalCounts,
  type SoundChoice,
} from './soundGroups';

const grouped = soundGroups.flatMap((group) => [...group.events]);
const groupOf = (id: string) => soundGroups.find((group) => group.id === id)!;
const defaults = (): SoundChoice => ({ say: [...defaultSay], tones: [...defaultTones] });

describe('soundGroups', () => {
  it('has eight groups in the order of the chooser', () => {
    expect(soundGroups.map((group) => group.id)).toEqual([
      'start',
      'heats',
      'laps',
      'pits',
      'weather',
      'driver_change',
      'penalties',
      'technical',
    ]);
  });

  it('puts every announcement and every tone in exactly one group', () => {
    expect(new Set(grouped).size).toBe(grouped.length);
    const says = grouped.map(sayKindOf).filter((kind) => kind !== null);
    const tones = grouped.map(toneKindOf).filter((kind) => kind !== null);
    expect([...says].sort()).toEqual([...sayKinds].sort());
    expect([...tones].sort()).toEqual([...toneKinds].sort());
  });

  it('gives the start lights a tone but no announcement', () => {
    expect(groupOf('start').events[0]).toBe('start_lights');
    expect(sayKindOf('start_lights')).toBeNull();
    expect(toneKindOf('start_lights')).toBe('start_lights');
  });

  it('gives events without a tone only an announcement', () => {
    expect(sayKindOf('pit_stop')).toBe('pit_stop');
    expect(toneKindOf('pit_stop')).toBeNull();
    expect(toneKindOf('penalty')).toBe('penalty');
  });

  it('puts the events where the chooser shows them', () => {
    expect(groupOf('weather').events).toEqual([
      'rain_coming',
      'rain_started',
      'rain_ending',
      'rain_stopped',
    ]);
    expect(groupOf('technical').events).toEqual(['connection_lost', 'start_refused']);
    expect(groupOf('heats').events).toContain('knocked_out');
    expect(groupOf('laps').events).toContain('lap_completed');
  });
});

describe('soundCounts', () => {
  it('counts what is on of the announcements and the tones of a group', () => {
    const laps = groupOf('laps').events;
    expect(soundCounts(laps, defaults())).toEqual({
      say: { on: 5, of: 6 },
      tones: { on: 4, of: 5 },
    });
    expect(soundCounts(laps, { say: [], tones: [] })).toEqual({
      say: { on: 0, of: 6 },
      tones: { on: 0, of: 5 },
    });
  });

  it('counts no tones in a group without any', () => {
    expect(soundCounts(groupOf('driver_change').events, defaults()).tones).toEqual({
      on: 0,
      of: 0,
    });
  });

  it('counts the start lights among the tones only', () => {
    const start = groupOf('start').events;
    const counts = soundCounts(start, { say: [], tones: ['start_lights'] });
    expect(counts.say).toEqual({ on: 0, of: start.length - 1 });
    expect(counts.tones.on).toBe(1);
  });

  it('counts over all events', () => {
    expect(totalCounts(defaults())).toEqual({
      say: { on: sayKinds.length - 1, of: sayKinds.length },
      tones: { on: toneKinds.length - 1, of: toneKinds.length },
    });
  });
});

describe('switchEvents', () => {
  it('switches the announcements and tones of a group on, in list order', () => {
    const choice: SoundChoice = { say: ['finished'], tones: [] };
    const next = switchEvents(choice, groupOf('penalties').events, true);
    expect(next.say).toEqual(
      sayKinds.filter((kind) => ['finished', 'penalty', 'stop_and_go_served'].includes(kind)),
    );
    expect(next.tones).toEqual(['penalty']);
  });

  it('switches a group off and leaves the other groups alone', () => {
    const next = switchEvents(defaults(), groupOf('start').events, false);
    expect(next.tones).not.toContain('start_lights');
    expect(next.say).not.toContain('race_started');
    expect(next.say).toContain('penalty');
    expect(next.tones).toContain('fuel_low');
    expect(next.say).toHaveLength(defaultSay.length - (groupOf('start').events.length - 1));
  });

  it('changes nothing for a group already as asked', () => {
    const all: SoundChoice = { say: bulkSay('all'), tones: bulkTones('all') };
    expect(switchEvents(all, groupOf('pits').events, true)).toEqual(all);
    const none: SoundChoice = { say: [], tones: [] };
    expect(switchEvents(none, groupOf('pits').events, false)).toEqual(none);
  });
});

describe('bulk choices', () => {
  it('switches all announcements on, off or to the defaults', () => {
    expect(bulkSay('all')).toEqual([...sayKinds]);
    expect(bulkSay('none')).toEqual([]);
    expect(bulkSay('default')).toEqual(sayKinds.filter((kind) => defaultSay.includes(kind)));
    expect(bulkSay('default')).not.toContain('lap_completed' satisfies SayKind);
  });

  it('switches all tones on, off or to the defaults', () => {
    expect(bulkTones('all')).toEqual([...toneKinds]);
    expect(bulkTones('none')).toEqual([]);
    expect(bulkTones('default')).toEqual(toneKinds.filter((kind) => defaultTones.includes(kind)));
    expect(bulkTones('default')).toContain('start_lights' satisfies ToneKind);
  });
});
