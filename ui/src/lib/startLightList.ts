// The start lights tab of the track profile editor: every start light of
// the track in one list, though each sits in its device in the file. A
// light's lamps are outputs of its device, or LEDs (`ledLight.ts`), and
// which it has depends on its type (`lamps.ts`); which devices can carry
// lamps, which one a new light goes to, changing one lamp or the type, and
// the problems of one light.

import type { Lamp } from './api';
import { deviceChoices, type DeviceChoice } from './devices';
import { lampSlots, type LampSlot, type LightType } from './lamps';
import { withLedType, type LedLightForm } from './ledLight';
import {
  MAX_START_LIGHTS,
  lampOf,
  trackLights,
  withLightType,
  type DeviceForm,
  type LampForm,
  type Problem,
  type StartLightForm,
  type TrackForm,
} from './profiles';

export {
  AMBER_LIGHTS,
  LAMP_SLOTS,
  LIGHT_TYPES,
  lampSlots,
  lampText,
  type FiveLightSlot,
  type LampSlot,
  type LightType,
} from './lamps';
export { lampOf };

/** Whether a device can carry a start light's lamps: every kind with
 * outputs, so not the simulator, nor an LED light, which is one itself, nor
 * a Bepfe-Impulselektronik, whose relays switch the track power only. */
function hasLampOutputs(device: DeviceForm): boolean {
  return device.kind !== 'simulator' && device.kind !== 'adalight' && device.kind !== 'bepfe';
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

/** Changes the LEDs of the LED light with the id `device`. */
export function updateLedLight(
  form: TrackForm,
  device: string,
  update: (light: LedLightForm) => LedLightForm,
): TrackForm {
  return {
    ...form,
    devices: form.devices.map((d) =>
      d.id === device ? { ...d, ledLight: update(d.ledLight) } : d,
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
    switch (slot.color) {
      case 'red':
        return { ...light, red: light.red.map((red, i) => (i === slot.index ? changed : red)) };
      case 'amber':
        return {
          ...light,
          ambers: light.ambers.map((amber, i) => (i === slot.index ? changed : amber)),
        };
      default:
        return { ...light, [slot.color]: changed };
    }
  });
}

/** Changes the type of start light `index` of the device with the id
 * `device` (an LED light has one): the lamps the new type has keep their
 * outputs or LEDs, the others lose them; LEDs as they were spread are
 * spread as the new type's (`withLightType`, `withLedType`). */
export function setLightType(
  form: TrackForm,
  device: string,
  index: number,
  type: LightType,
): TrackForm {
  const leds = form.devices.some((d) => d.id === device && d.kind === 'adalight');
  return leds
    ? updateLedLight(form, device, (light) => withLedType(light, type))
    : updateStartLight(form, device, index, (light) => withLightType(light, type));
}

/** Sets whether yellow (a drag tree's ambers) flashes (else stays steady) for start light
 * `index` of the device with the id `device` (an LED light has one). */
export function setYellowBlinks(
  form: TrackForm,
  device: string,
  index: number,
  yellowBlinks: boolean,
): TrackForm {
  const leds = form.devices.some((d) => d.id === device && d.kind === 'adalight');
  return leds
    ? updateLedLight(form, device, (light) => ({ ...light, yellowBlinks }))
    : updateStartLight(form, device, index, (light) => ({ ...light, yellowBlinks }));
}

/** The lamp `slot` as the service names it in a test: `red_1` to `red_5`
 * (the one red of a traffic light or a drag tree is `red_1`), `amber_1` to
 * `amber_3`, `green`, `yellow`. */
export function testLamp(slot: LampSlot): Lamp {
  switch (slot.color) {
    case 'red':
      return `red_${slot.index + 1}` as Lamp;
    case 'amber':
      return `amber_${slot.index + 1}` as Lamp;
    default:
      return slot.color;
  }
}

/** The lamps of a light of `type` to test one at a time, in the order the
 * pages list them, each with its name for the service. */
export function testLamps(type: LightType): { slot: LampSlot; lamp: Lamp }[] {
  return lampSlots(type).map((slot) => ({ slot, lamp: testLamp(slot) }));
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
