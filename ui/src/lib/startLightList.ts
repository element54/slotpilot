// The start lights tab of the track profile editor: every start light of
// the track in one list, though each sits in its device in the file. A
// light's lamps are outputs of its device; which devices can carry lamps,
// which one a new light goes to, changing one lamp, and the problems of
// one light.

import { deviceChoices, type DeviceChoice } from './devices';
import {
  MAX_START_LIGHTS,
  RED_LIGHTS,
  trackLights,
  type DeviceForm,
  type LampForm,
  type Problem,
  type StartLightForm,
  type TrackForm,
} from './profiles';

/** A lamp of a start light: red 1 to 5 (`index` from 0), green or yellow. */
export type LampSlot = { color: 'red'; index: number } | { color: 'green' } | { color: 'yellow' };

/** The lamps of a start light in the order the table lists them. */
export const LAMP_SLOTS: readonly LampSlot[] = [
  ...Array.from({ length: RED_LIGHTS }, (_, index) => ({ color: 'red' as const, index })),
  { color: 'green' },
  { color: 'yellow' },
];

/** The lamp `slot` of a light. */
export function lampOf(light: StartLightForm, slot: LampSlot): LampForm {
  return slot.color === 'red' ? light.red[slot.index] : light[slot.color];
}

/** Whether a device can carry a start light's lamps: every kind with
 * outputs, so not the simulator. */
function hasLampOutputs(device: DeviceForm): boolean {
  return device.kind !== 'simulator';
}

/** The devices a new start light may go to, in the form's order. */
export function lampDevices(form: Pick<TrackForm, 'devices'>): DeviceChoice[] {
  const able = new Set(form.devices.filter(hasLampOutputs).map((device) => device.id));
  return deviceChoices(form).filter((choice) => able.has(choice.id));
}

/** The device a new start light goes to unless another is chosen: the
 * main device if it can carry lamps, else the first that can; `null` if
 * none can. */
export function proposedLightDevice(form: Pick<TrackForm, 'devices'>): string | null {
  const devices = lampDevices(form);
  return (devices.find((device) => device.main) ?? devices[0])?.id ?? null;
}

/** Whether a start light can be added: a device can carry it and the
 * track has fewer than `MAX_START_LIGHTS`. */
export function canAddStartLight(form: Pick<TrackForm, 'devices'>): boolean {
  return lampDevices(form).length > 0 && trackLights(form).length < MAX_START_LIGHTS;
}

/** Changes start light `index` (from 0) of the device with the id
 * `device`; the form as it was if there is no such light. */
function updateStartLight(
  form: TrackForm,
  device: string,
  index: number,
  update: (light: StartLightForm) => StartLightForm,
): TrackForm {
  const found = form.devices.find((d) => d.id === device);
  if (!found || index < 0 || index >= found.startLights.length) return form;
  return {
    ...form,
    devices: form.devices.map((d) =>
      d === found
        ? { ...d, startLights: d.startLights.map((l, i) => (i === index ? update(l) : l)) }
        : d,
    ),
  };
}

/** Sets the output number and/or level of lamp `slot` of start light
 * `index` of the device with the id `device`. */
export function setLamp(
  form: TrackForm,
  device: string,
  index: number,
  slot: LampSlot,
  lamp: Partial<LampForm>,
): TrackForm {
  return updateStartLight(form, device, index, (light) => {
    const changed = { ...lampOf(light, slot), ...lamp };
    return slot.color === 'red'
      ? { ...light, red: light.red.map((red, i) => (i === slot.index ? changed : red)) }
      : { ...light, [slot.color]: changed };
  });
}

/** Sets whether yellow flashes (else stays steady) for start light
 * `index` of the device with the id `device`. */
export function setYellowBlinks(
  form: TrackForm,
  device: string,
  index: number,
  yellowBlinks: boolean,
): TrackForm {
  return updateStartLight(form, device, index, (light) => ({ ...light, yellowBlinks }));
}

/** Whether a problem is about start lights, so the list shows it at its
 * light (or above the lights, for all of them together). */
export function isLightProblem(problem: Problem): boolean {
  return problem.key.startsWith('profiles.lights.problem.');
}

/** The start light problems among `problems` of the light numbered
 * `number` (counting from 1 over all devices, as `trackLights` does), or
 * with `null` those of all lights together, such as too many. */
export function lightProblems(problems: readonly Problem[], number: number | null): Problem[] {
  return problems.filter(
    (problem) => isLightProblem(problem) && (problem.params?.number ?? null) === number,
  );
}
