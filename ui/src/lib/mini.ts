// The setup of a mini race: a race without a race profile.

import type { MiniRace } from './protocol';

/** The fields race control fills in; both lengths are kept so switching
 * between lap and time race does not lose either. */
export interface MiniForm {
  mode: 'laps' | 'time';
  laps: number;
  minutes: number;
  fuel: boolean;
  /** Percent of a full tank used per lap. */
  fuelPerLap: number;
  startLights: boolean;
}

const DEFAULT_LAPS = 10;
const DEFAULT_MINUTES = 5;
const DEFAULT_FUEL_PER_LAP = 5;

/** The form for the settings `mini`. */
export function miniForm(mini: MiniRace): MiniForm {
  const { length } = mini;
  return {
    mode: length.kind,
    laps: length.kind === 'laps' ? length.laps : DEFAULT_LAPS,
    minutes: length.kind === 'time' ? length.duration_s / 60 : DEFAULT_MINUTES,
    fuel: (mini.fuel_per_lap ?? null) !== null,
    fuelPerLap: mini.fuel_per_lap ?? DEFAULT_FUEL_PER_LAP,
    startLights: mini.start_lights ?? false,
  };
}

/** The settings the form stands for, or `null` if they make no race. */
export function miniRace(form: MiniForm): MiniRace | null {
  let length: MiniRace['length'];
  if (form.mode === 'laps') {
    if (!Number.isInteger(form.laps) || form.laps < 1) return null;
    length = { kind: 'laps', laps: form.laps };
  } else {
    if (!(form.minutes > 0)) return null;
    length = { kind: 'time', duration_s: Math.round(form.minutes * 60) };
  }
  if (form.fuel && !(form.fuelPerLap > 0 && form.fuelPerLap <= 100)) return null;
  return {
    length,
    fuel_per_lap: form.fuel ? form.fuelPerLap : null,
    start_lights: form.startLights,
  };
}
