// Profile files the tests of the track and race profile forms share.

import type { DeviceFile } from './devices';
import type { RaceFile } from './race';
import type { ButtonFile, ButtonForm, TrackFile } from './track';

export const simulator: DeviceFile = {
  id: 'sim',
  name: 'Simulator',
  main: true,
  connection: { kind: 'simulator' },
};

export const trackFile: TrackFile = {
  format: 'slotpilot.track',
  version: 2,
  name: 'Home track',
  grid: 'past_line',
  devices: [simulator],
  lanes: [
    { name: 'Left', color: '#3b82f6', min_lap_s: 1.5 },
    { color: '#ef4444', min_lap_s: 2 },
  ],
};

export const raceFile: RaceFile = {
  format: 'slotpilot.race',
  version: 1,
  name: '5 minutes',
  mode: { kind: 'time', duration_s: 300 },
  finish: 'after_leader',
  pause: { running_lap: 'restart', race_clock: 'stops' },
  practice: { ranking: 'laps', time_limit_s: 600 },
  qualifying: { length: { kind: 'laps', laps: 5 }, format: 'one_at_a_time', lane: 2 },
};

export const due: DeviceFile = {
  id: 'due',
  name: 'Due',
  main: true,
  connection: { kind: 'cockpitxp_arduino_due', port: '/dev/ttyACM0' },
};

/** The buttons of `wiredFile`: lane 1's chaos button, a chaos button and
 * a chaos switch of no lane. */
export const wiredButtons: ButtonFile[] = [
  { device: 'due', input: 3, active: 'low', action: 'chaos', lane: 1 },
  { device: 'due', input: 7, active: 'low', action: 'chaos' },
  { device: 'due', input: 8, active: 'high', kind: 'switch', action: 'chaos' },
];

export const wiredFile: TrackFile = {
  ...trackFile,
  devices: [due],
  lanes: [
    {
      ...trackFile.lanes[0],
      sensor: { device: 'due', input: 1, active: 'low' },
      power: { device: 'due', output: 1, on: 'high' },
    },
    { ...trackFile.lanes[1], sensor: { device: 'due', input: 2, active: 'high' } },
  ],
  buttons: wiredButtons,
};

/** `wiredFile` with its buttons as files before `buttons` had them: in
 * the lane and `chaos_buttons`. */
export const olderWiredFile: TrackFile = {
  ...trackFile,
  devices: [due],
  lanes: [
    { ...wiredFile.lanes[0], chaos_button: { device: 'due', input: 3, active: 'low' } },
    wiredFile.lanes[1],
  ],
  chaos_buttons: [
    { device: 'due', input: 7, active: 'low' },
    { device: 'due', input: 8, active: 'high', kind: 'switch' },
  ],
};

/** A chaos button on `number` of `device`, of `lane` (from 1) or of none,
 * as the form edits it. */
export function chaosButton(device: string, number: number, lane: number | null): ButtonForm {
  return { device, number, level: 'low', switch: false, action: 'chaos', lane };
}

/** The wired track with its only device on another connection. */
