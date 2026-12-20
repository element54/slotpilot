// Which start lights at the track show which start mode, for the hints
// beside the race profile's start modes and race control's notice before a
// start. A light shows the start modes of its type (a drag tree both drag
// modes) and every light the green of a start by race control and of a Le
// Mans start, each only with the lamps the mode needs wired; for any other
// mode it stays dark. The types and the wired lamps come from the status
// (`DeviceStatus.start_lights`), as race control cannot read track
// profiles.

import type { Lamp } from './api';
import type { Translate } from './i18n';
import type { LightType } from './lamps';
import type { RaceFile, StartMode, StartModeChoice } from './profiles';
import { startModeChoice } from './profiles';
import type { DeviceStatus, MiniRace, RaceStatus, SessionKind, StartLights } from './protocol';
import { isCountingDown } from './startLights';

/** How a light shows a start mode: whole, only in part (some lamps it
 * needs are not wired) or not at all. */
export type Showing = 'shown' | 'partly' | 'dark';

/** What a start mode needs of a light that may show it: the light types
 * that may, the lamps it needs, each entry a choice of which one wired is
 * enough, and the lamps it lights, of which one wired shows it in part.
 * A drag tree's red is no part of it, as it shows only a false start. */
interface Needs {
  types: readonly LightType[];
  needs: readonly (readonly Lamp[])[];
  lights: readonly Lamp[];
}

const REDS: readonly Lamp[] = ['red_1', 'red_2', 'red_3', 'red_4', 'red_5'];
const AMBERS: readonly Lamp[] = ['amber_1', 'amber_2', 'amber_3'];
const ALL_TYPES: readonly LightType[] = ['f1', 'traffic_light', 'drag_tree'];
const GREEN_ONLY: Needs = { types: ALL_TYPES, needs: [['green']], lights: ['green'] };

/** Per start mode:
 * - Five-light start: any red, as a light with fewer reds counts down on those
 *   it has and starts with lights out; green alone shows only the start.
 * - Traffic light: its red, yellow and green.
 * - Drag Sportsman: all three ambers, one after the other, and green.
 * - Drag Pro: any amber, as all come on together, and green.
 * - Race control and Le Mans: green, on a light of any type. */
const NEEDS: Record<StartMode, Needs> = {
  f1: { types: ['f1'], needs: [REDS], lights: [...REDS, 'green'] },
  traffic_light: {
    types: ['traffic_light'],
    needs: [['red_1'], ['yellow'], ['green']],
    lights: ['red_1', 'yellow', 'green'],
  },
  drag_sportsman: {
    types: ['drag_tree'],
    needs: [['amber_1'], ['amber_2'], ['amber_3'], ['green']],
    lights: [...AMBERS, 'green'],
  },
  drag_pro: { types: ['drag_tree'], needs: [AMBERS, ['green']], lights: [...AMBERS, 'green'] },
  race_control: GREEN_ONLY,
  le_mans: GREEN_ONLY,
};

/** How a light of `type` with the lamps `lamps` wired shows `mode`. */
export function howShown(
  light: { type: LightType; lamps: readonly Lamp[] },
  mode: StartMode,
): Showing {
  const { types, needs, lights } = NEEDS[mode];
  if (!types.includes(light.type)) return 'dark';
  const wired = (lamp: Lamp) => light.lamps.includes(lamp);
  if (needs.every((choice) => choice.some(wired))) return 'shown';
  return lights.some(wired) ? 'partly' : 'dark';
}

/** A start light at the track: its number over all devices (counting from
 * 1, as the track profile editor numbers them), its type, the lamps wired
 * and the name of its device. */
export interface HardwareLight {
  number: number;
  type: LightType;
  lamps: readonly Lamp[];
  device: string;
}

/** The start lights of the devices, numbered over all of them in their
 * order (the track profile's). */
export function hardwareLights(
  devices: readonly Pick<DeviceStatus, 'id' | 'name' | 'start_lights'>[],
): HardwareLight[] {
  let number = 0;
  return devices.flatMap((device) =>
    device.start_lights.map(({ type, lamps }) => ({
      number: ++number,
      type,
      lamps,
      device: device.name.trim() || device.id,
    })),
  );
}

/** The lights that show `mode`, those that show it in part and those that
 * stay dark for it. */
export function splitLights(
  mode: StartMode,
  lights: readonly HardwareLight[],
): Record<Showing, HardwareLight[]> {
  const split: Record<Showing, HardwareLight[]> = { shown: [], partly: [], dark: [] };
  for (const light of lights) split[howShown(light, mode)].push(light);
  return split;
}

/** The lights named in a sentence: "start light 2 (Drag tree, LED board)". */
function lightList(lights: readonly HardwareLight[], t: Translate): string {
  return lights
    .map((light) =>
      t('profiles.light_hint.light', {
        number: light.number,
        type: t(`profiles.light_type.${light.type}`),
        device: light.device,
      }),
    )
    .join(', ');
}

/** The hint beside an occasion's start mode in the race profile editor:
 * which start lights of the devices show it, which only in part and which
 * stay dark; `null` for no start mode or a track without start lights. */
export function modeHint(
  mode: StartModeChoice,
  devices: readonly Pick<DeviceStatus, 'id' | 'name' | 'start_lights'>[],
  t: Translate,
): string | null {
  if (mode === 'none') return null;
  const { shown, partly, dark } = splitLights(mode, hardwareLights(devices));
  const parts = [
    shown.length > 0 ? t('profiles.light_hint.shown', { lights: lightList(shown, t) }) : null,
    partly.length > 0 ? t('profiles.light_hint.partly', { lights: lightList(partly, t) }) : null,
    dark.length > 0 ? t('profiles.light_hint.dark', { lights: lightList(dark, t) }) : null,
  ].filter((part) => part !== null);
  return parts.length > 0 ? parts.join(' ') : null;
}

/** What the next start is: a race or heat, a qualifying run or a mini
 * race; `null` when race control is told nothing of it: in practice, which
 * never has start lights, during or after a run and while the lights
 * count down. */
export function nextStartOccasion(snapshot: {
  kind: SessionKind;
  state: RaceStatus;
  start_lights: StartLights | null;
}): 'race' | 'qualifying' | 'mini' | null {
  if (snapshot.state !== 'setup' && snapshot.state !== 'between_runs') return null;
  if (isCountingDown(snapshot.start_lights)) return null;
  return snapshot.kind === 'practice' ? null : snapshot.kind;
}

/** The start mode of the next start of `occasion`: the race profile's for
 * it (a profile without start lights has none), the five-light start for a
 * mini race with start lights; `null` while the race profile is not read yet.
 * On a Control Unit (`controlUnit`) always the five-light start, which its
 * own lights count down. */
export function nextStartMode(
  occasion: 'race' | 'qualifying' | 'mini',
  race: RaceFile | null,
  mini: Pick<MiniRace, 'start_lights'>,
  controlUnit = false,
): StartModeChoice | null {
  // A Control Unit's own start lights count down, shown as five-light
  // start lights, whatever the race profile says.
  if (controlUnit) return 'f1';
  if (occasion === 'mini') return mini.start_lights ? 'f1' : 'none';
  if (race === null) return null;
  return race.start_lights ? startModeChoice(race.start_lights[occasion]) : 'none';
}

/** What race control is told before a start of `mode`: which start lights
 * at the track stay dark and which show it only in part; `null` if every
 * light shows it, for no start mode and for one not known yet. */
export function darkLightsNotice(
  mode: StartModeChoice | null,
  devices: readonly Pick<DeviceStatus, 'id' | 'name' | 'start_lights'>[],
  t: Translate,
): string | null {
  if (mode === null || mode === 'none') return null;
  const { partly, dark } = splitLights(mode, hardwareLights(devices));
  const name = t(`profiles.start_mode.${mode}`);
  const parts = [
    dark.length > 0
      ? t('race.lights_dark.notice', { mode: name, lights: lightList(dark, t) })
      : null,
    partly.length > 0
      ? t(dark.length > 0 ? 'race.lights_dark.also_partly' : 'race.lights_dark.partly', {
          mode: name,
          lights: lightList(partly, t),
        })
      : null,
  ].filter((part) => part !== null);
  return parts.length > 0 ? parts.join(' ') : null;
}
