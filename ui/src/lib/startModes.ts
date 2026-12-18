// Which start lights at the track show which start mode, for the hints
// beside the race profile's start modes and race control's notice before a
// start. A light shows the start modes of its type (a drag tree both drag
// modes) and every light the green of a start by race control and of a Le
// Mans start; for any other mode it stays dark. The types come from the
// status (`DeviceStatus.start_lights`), as race control cannot read track
// profiles.

import type { Translate } from './i18n';
import type { LightType } from './lamps';
import type { RaceFile, StartMode, StartModeChoice } from './profiles';
import { startModeChoice } from './profiles';
import type { DeviceStatus, MiniRace, RaceStatus, SessionKind, StartLights } from './protocol';
import { isCountingDown } from './startLights';

/** The start modes a light of each type counts down with. */
const OWN_MODES: Record<LightType, readonly StartMode[]> = {
  f1: ['f1'],
  traffic_light: ['traffic_light'],
  drag_tree: ['drag_sportsman', 'drag_pro'],
};

/** Whether a start light of `type` shows the start mode `mode`. */
export function showsMode(type: LightType, mode: StartMode): boolean {
  return mode === 'race_control' || mode === 'le_mans' || OWN_MODES[type].includes(mode);
}

/** A start light at the track: its number over all devices (counting from
 * 1, as the track profile editor numbers them), its type and the name of
 * its device. */
export interface HardwareLight {
  number: number;
  type: LightType;
  device: string;
}

/** The start lights of the devices, numbered over all of them in their
 * order (the track profile's). */
export function hardwareLights(
  devices: readonly Pick<DeviceStatus, 'id' | 'name' | 'start_lights'>[],
): HardwareLight[] {
  let number = 0;
  return devices.flatMap((device) =>
    device.start_lights.map((type) => ({
      number: ++number,
      type,
      device: device.name.trim() || device.id,
    })),
  );
}

/** The lights that show `mode` and those that stay dark for it. */
export function splitLights(
  mode: StartMode,
  lights: readonly HardwareLight[],
): { shown: HardwareLight[]; dark: HardwareLight[] } {
  return {
    shown: lights.filter((light) => showsMode(light.type, mode)),
    dark: lights.filter((light) => !showsMode(light.type, mode)),
  };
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
 * which start lights of the devices show it and which stay dark; `null`
 * for no start mode or a track without start lights. */
export function modeHint(
  mode: StartModeChoice,
  devices: readonly Pick<DeviceStatus, 'id' | 'name' | 'start_lights'>[],
  t: Translate,
): string | null {
  if (mode === 'none') return null;
  const { shown, dark } = splitLights(mode, hardwareLights(devices));
  const parts = [
    shown.length > 0 ? t('profiles.light_hint.shown', { lights: lightList(shown, t) }) : null,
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
 * it (a profile without start lights has none), Formula 1 for a mini race
 * with start lights; `null` while the race profile is not read yet. */
export function nextStartMode(
  occasion: 'race' | 'qualifying' | 'mini',
  race: RaceFile | null,
  mini: Pick<MiniRace, 'start_lights'>,
): StartModeChoice | null {
  if (occasion === 'mini') return mini.start_lights ? 'f1' : 'none';
  if (race === null) return null;
  return race.start_lights ? startModeChoice(race.start_lights[occasion]) : 'none';
}

/** What race control is told before a start of `mode`: which start lights
 * at the track stay dark; `null` if none does, for no start mode and for
 * one not known yet. */
export function darkLightsNotice(
  mode: StartModeChoice | null,
  devices: readonly Pick<DeviceStatus, 'id' | 'name' | 'start_lights'>[],
  t: Translate,
): string | null {
  if (mode === null || mode === 'none') return null;
  const { dark } = splitLights(mode, hardwareLights(devices));
  return dark.length === 0
    ? null
    : t('race.lights_dark.notice', {
        mode: t(`profiles.start_mode.${mode}`),
        lights: lightList(dark, t),
      });
}
