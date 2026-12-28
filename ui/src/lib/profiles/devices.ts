// The devices of a track profile and the start lights on them: their files,
// their forms and what is wrong with them.

import type { TrackConnectionFile, TrackController as ControllerFile } from '../api';
import { limitParams, limits } from '../limits';
import {
  controllerFile,
  currentConnection,
  hasPort,
  isCarreraCu,
  validBoxNumber,
  validCuAddress,
  type BepfeLight,
  type ConnectionForm,
  type ConnectionKind,
} from '../controllerConnection';
import {
  AMBER_LIGHTS,
  RED_LIGHTS,
  hasSlot,
  lampOf as slotOf,
  lampSlots,
  type LampSlot,
  type LightType,
} from '../lamps';
import {
  LED_BAUDS,
  MAX_LEDS,
  hasLed,
  ledLightFile,
  ledLightForm,
  ledSize,
  newLedLight,
  wledBaud,
  type LedBaud,
  type LedLightForm,
} from '../ledLight';
import { OSRP_TCP_PORT, validHost, validTcpPort, validUid } from '../osrp';
import { RPI_GPIO_LAST } from '../rpiGpio';
import type { NumberField, Problem, Schemas } from './shared';
import type { TrackForm } from './track';

/** The highest input and output numbers a track profile may name. */
export const MAX_INPUT = limits.input;
export const MAX_OUTPUT = limits.output;
/** The Cockpit-XP Arduino Due has no input above 64. */
const COCKPITXP_MAX_INPUT = 64;
/** The Cockpit-XP controllers have no output above 16. */
const COCKPITXP_MAX_OUTPUT = 16;
const USB_BOX_MAX_PIN = 16;
export { MAX_BOX_NUMBER, hasPort } from '../controllerConnection';

/** The highest input and output numbers the controller may have; 0 for an
 * LED light and a Control Unit, which have no pins. */
export function pinLimits(controller: ControllerFile['kind']): { input: number; output: number } {
  switch (controller) {
    case 'cockpitxp_usb_box':
      return { input: USB_BOX_MAX_PIN, output: USB_BOX_MAX_PIN };
    case 'cockpitxp_arduino_due':
      return { input: COCKPITXP_MAX_INPUT, output: COCKPITXP_MAX_OUTPUT };
    case 'rpi_gpio':
      return { input: RPI_GPIO_LAST, output: RPI_GPIO_LAST };
    case 'bepfe':
      return { input: limits.bepfe_pins, output: limits.bepfe_pins };
    case 'adalight':
    case 'carrera_cu_serial':
    case 'carrera_cu_ble':
      return { input: 0, output: 0 };
    default:
      return { input: MAX_INPUT, output: MAX_OUTPUT };
  }
}

export type Level = Schemas['TrackProfileLevel'];

/** A device of the track: its connection and the start lights on it. */
export type DeviceFile = Schemas['TrackProfileDevice'];

/** What happens when a device fails during a race: the race pauses, or
 * race control is only warned (no effect on the main device). */
export type OnFailure = NonNullable<DeviceFile['on_failure']>;

export { RED_LIGHTS };

/** The most devices a track profile may have, and the most start lights
 * all of them together, as the service allows. */
export const MAX_DEVICES = limits.devices;
export const MAX_START_LIGHTS = limits.start_lights;

/** A start light on a device's outputs; each lamp optional, at least one
 * needed. */
type StartLightFile = Schemas['TrackProfileStartLightOutputs'];

/** A lamp of a start light: an output of the light's device. */
export type LampFile = Schemas['TrackProfileLampOutput'];

/** A lamp of a start light as the form edits it, on the light's device;
 * `number` is `null` while nothing is wired and `NaN` while the field
 * holds text that names no pin (`pinFromText`), which `trackProblems`
 * reports. */
export interface LampForm {
  number: NumberField;
  level: Level;
}

/** A device as the form edits it: the connection's fields (of every
 * kind, those of kinds not chosen kept for switching back), what only a
 * track profile sets, and the start lights on its outputs. */
export interface DeviceForm extends ConnectionForm {
  /** Made from the name when the device is added (`deviceIdFrom`) and
   * never changed afterwards; pins refer to the device by it. */
  id: string;
  name: string;
  /** Whether its clock times the race; exactly one device is. */
  main: boolean;
  onFailure: OnFailure;
  /** Whether the simulator stops all cars at once, as a digital system,
   * instead of switching a relay per lane. */
  simHalts: boolean;
  /** Whether the simulator runs start lights of its own instead of the
   * service timing them. */
  simOwnLights: boolean;
  /** An LED light's speed, and whether it runs WLED and is switched to
   * it on connecting. */
  baud: LedBaud;
  switchWled: boolean;
  /** The start lights on its outputs; an LED light has none of them but
   * `ledLight`, which counts for that kind only. */
  startLights: StartLightForm[];
  ledLight: LedLightForm;
}

/** A start light on its device's outputs as the form edits it: its type,
 * five red and three amber slots whose empty ones are left out, green and
 * yellow. Only the lamps of its type count (`lampSlots`); the others stay
 * empty. */
export interface StartLightForm {
  type: LightType;
  red: LampForm[];
  /** A drag tree's ambers, from the top. */
  ambers: LampForm[];
  green: LampForm;
  yellow: LampForm;
  /** Whether yellow (a drag tree's ambers) flashes during a pause. */
  yellowBlinks: boolean;
}

const noLamp = (): LampForm => ({ number: null, level: 'low' });

const lampForm = (pin?: LampFile): LampForm =>
  pin ? { number: pin.output, level: pin.on } : noLamp();

/** A start light with no lamp wired yet. */
export function newStartLight(): StartLightForm {
  return startLightForm();
}

/** A light's form from the file; one without a type is five-light start
 * lights. */
function startLightForm(file?: StartLightFile): StartLightForm {
  const red = file?.red ?? [];
  const ambers = file?.ambers ?? [];
  return {
    type: file?.type ?? 'f1',
    red: Array.from({ length: RED_LIGHTS }, (_, index) => lampForm(red[index])),
    ambers: Array.from({ length: AMBER_LIGHTS }, (_, index) => lampForm(ambers[index])),
    green: lampForm(file?.green),
    yellow: lampForm(file?.yellow),
    yellowBlinks: file?.yellow_blinks ?? true,
  };
}

/** The lamp `slot` of a light. */
export function lampOf(light: StartLightForm, slot: LampSlot): LampForm {
  return slotOf(light, slot) ?? noLamp();
}

/** The light as one of `type`: the lamps the new type has keep their
 * outputs, the others are emptied. */
export function withLightType(light: StartLightForm, type: LightType): StartLightForm {
  const keep = (lamp: LampForm, slot: LampSlot) => (hasSlot(type, slot) ? lamp : noLamp());
  return {
    ...light,
    type,
    red: light.red.map((lamp, index) => keep(lamp, { color: 'red', index })),
    ambers: light.ambers.map((lamp, index) => keep(lamp, { color: 'amber', index })),
    green: keep(light.green, { color: 'green' }),
    yellow: keep(light.yellow, { color: 'yellow' }),
  };
}

/** The id of the device that pins not wired yet are on: the main
 * device, else the first; beside a Control Unit as the main device, which
 * has no pins, the first other device with pins; `''` without devices. */
export function defaultDevice(form: Pick<TrackForm, 'devices'>): string {
  const main = form.devices.find((device) => device.main);
  if (main && isCarreraCu(main.kind)) {
    const wired = form.devices.find((device) => pinLimits(device.kind).input > 0);
    if (wired) return wired.id;
  }
  return (main ?? form.devices[0])?.id ?? '';
}

/** Whether the pins of a device of the kind have levels: an input is
 * active, and an output on, when high or low as the track is wired. Those
 * of a Bepfe-Impulselektronik have none: it reports that a car passed and
 * not for how long, so it takes neither buttons nor refuel sensors. */
export function hasLevels(kind: ConnectionKind): boolean {
  return kind !== 'bepfe';
}

/** The device that a button or a refuel sensor not wired yet is on: the
 * usual one (`defaultDevice`) unless its inputs have no levels, then the
 * first with pins that have, if any. */
export function buttonDevice(form: Pick<TrackForm, 'devices'>): string {
  const usual = defaultDevice(form);
  const kind = form.devices.find((device) => device.id === usual)?.kind;
  if (kind === undefined || hasLevels(kind)) return usual;
  const able = form.devices.find((device) => takesButtons(device.kind));
  return able?.id ?? usual;
}

/** Whether buttons can be wired to a device of the kind: any with pins
 * that have levels, so not the simulator, which plays its buttons itself. */
export function takesButtons(kind: ConnectionKind): boolean {
  return kind !== 'simulator' && hasLevels(kind) && pinLimits(kind).input > 0;
}

/** The device marked as the main device (the first, should several be). */
export function mainDevice(form: Pick<TrackForm, 'devices'>): DeviceForm | undefined {
  return form.devices.find((device) => device.main);
}

/** A device of `kind` with the fields of every other kind empty, not the
 * main device, pausing the race when it fails. */
export function newDeviceForm(id: string, name: string, kind: ConnectionKind): DeviceForm {
  return {
    id,
    name,
    main: false,
    onFailure: 'pause',
    kind,
    port: '',
    boxNumber: null,
    tcpBy: 'uid',
    host: '',
    tcpPort: null,
    uid: '',
    address: '',
    simHalts: false,
    simOwnLights: false,
    baud: LED_BAUDS[0],
    switchWled: false,
    bepfeRelays: 'standard',
    bepfeLight: null,
    startLights: [],
    ledLight: newLedLight(),
  };
}

/** The fields of a device with the connection `connection` (a device
 * file's), e.g. to fill the connector test's fields. */
export function connectionFormFrom(connection: TrackConnectionFile): DeviceForm {
  return deviceForm({ id: '', name: '', connection });
}

/** A device's form from its file. */
export function deviceForm(file: DeviceFile): DeviceForm {
  const connection = currentConnection(file.connection);
  return {
    ...newDeviceForm(file.id, file.name, connection.kind),
    main: file.main === true,
    onFailure: file.on_failure ?? 'pause',
    port: 'port' in connection && hasPort(connection.kind) ? String(connection.port) : '',
    address: connection.kind === 'carrera_cu_ble' ? (connection.address ?? '') : '',
    boxNumber: connection.kind === 'cockpitxp_usb_box' ? (connection.box_number ?? null) : null,
    ...tcpForm(connection),
    simHalts: connection.kind === 'simulator' && connection.halts === true,
    simOwnLights: connection.kind === 'simulator' && connection.own_start_lights === true,
    ...(connection.kind === 'adalight'
      ? { baud: connection.baud ?? LED_BAUDS[0], switchWled: connection.switch_wled === true }
      : {}),
    ...(connection.kind === 'bepfe'
      ? {
          bepfeRelays: connection.relays ?? 'standard',
          bepfeLight: connection.start_light ?? null,
        }
      : {}),
    startLights: (file.start_lights ?? []).flatMap((light) =>
      light.kind === 'outputs' ? [startLightForm(light)] : [],
    ),
    ...ledLightOf(file),
  };
}

/** The LED light of a device that has one. */
function ledLightOf(file: DeviceFile): { ledLight?: LedLightForm } {
  const light = (file.start_lights ?? []).find((light) => light.kind === 'leds');
  return light ? { ledLight: ledLightForm(light) } : {};
}

const lampFile = (pin: LampForm): LampFile | undefined =>
  pin.number === null ? undefined : { output: pin.number, on: pin.level };

/** A device's file: `main` and `on_failure` only where they differ from
 * the default, start lights only if it has any. */
export function deviceFile(device: DeviceForm): DeviceFile {
  const lights =
    device.kind === 'adalight'
      ? [ledLightFile(device.ledLight)]
      : device.startLights.map(startLightFile);
  return {
    id: device.id,
    name: device.name.trim(),
    ...(device.main ? { main: true } : {}),
    ...(device.onFailure === 'pause' ? {} : { on_failure: device.onFailure }),
    connection: connectionFile(device),
    ...(lights.length > 0 ? { start_lights: lights } : {}),
  };
}

/** A start light's file: only the lamps its type has, the reds and
 * ambers in order with empty ones left out, the type only if it is not
 * five-light start lights, and whether yellow blinks only when it does not. */
function startLightFile(form: StartLightForm): StartLightFile {
  const wired = (slot: LampSlot) =>
    hasSlot(form.type, slot) ? lampFile(lampOf(form, slot)) : undefined;
  const red = form.red
    .map((_, index) => wired({ color: 'red', index }))
    .filter((pin) => pin !== undefined);
  const ambers = form.ambers
    .map((_, index) => wired({ color: 'amber', index }))
    .filter((pin) => pin !== undefined);
  const green = wired({ color: 'green' });
  const yellow = wired({ color: 'yellow' });
  return {
    kind: 'outputs',
    ...(form.type === 'f1' ? {} : { type: form.type }),
    ...(red.length > 0 ? { red } : {}),
    ...(ambers.length > 0 ? { ambers } : {}),
    ...(green ? { green } : {}),
    ...(yellow ? { yellow } : {}),
    ...(form.yellowBlinks ? {} : { yellow_blinks: false }),
  } as StartLightFile;
}

/** Whether a start light has at least one lamp of its type wired. */
export function hasLamp(light: StartLightForm): boolean {
  return lampSlots(light.type).some((slot) => lampOf(light, slot).number !== null);
}

/** The fields of an OSRP device on the network or over Bluetooth LE. */
function tcpForm(
  controller: ControllerFile,
): Pick<DeviceForm, 'tcpBy' | 'host' | 'tcpPort' | 'uid'> {
  if (controller.kind === 'osrp_ble') {
    return { tcpBy: 'uid', host: '', tcpPort: null, uid: controller.uid };
  }
  if (controller.kind !== 'osrp_tcp') return { tcpBy: 'uid', host: '', tcpPort: null, uid: '' };
  return 'uid' in controller
    ? { tcpBy: 'uid', host: '', tcpPort: null, uid: controller.uid }
    : { tcpBy: 'address', host: controller.host, tcpPort: controller.port ?? null, uid: '' };
}

/** A device's connection, with what only a track profile sets: the
 * simulator's options and an LED light's speed unless the usual. */
export function connectionFile(device: DeviceForm): ControllerFile {
  if (device.kind === 'simulator') {
    return {
      kind: 'simulator',
      ...(device.simHalts ? { halts: true } : {}),
      ...(device.simOwnLights ? { own_start_lights: true } : {}),
    };
  }
  const controller = controllerFile(device);
  if (controller.kind === 'adalight') {
    return {
      ...controller,
      ...(device.baud === LED_BAUDS[0] ? {} : { baud: device.baud }),
      ...(device.switchWled ? { switch_wled: true } : {}),
    };
  }
  return controller;
}

/** A start light of the track, with the device it is on: `index` its
 * place among the device's lights, `number` its place among all the
 * track's lights (counting from 1), as the start lights tab lists them. */
export interface TrackLight {
  device: DeviceForm;
  index: number;
  number: number;
  /** `null` for the LEDs of an LED light (`device.ledLight`) and for `own`. */
  light: StartLightForm | null;
  /** The light plugged into a Bepfe-Impulselektronik, set with its
   * connection; `null` for every other. */
  own: BepfeLight | null;
}

/** Every start light of the track, device by device in their order, as the
 * service counts them. */
export function trackLights(form: Pick<TrackForm, 'devices'>): TrackLight[] {
  let number = 0;
  return form.devices.flatMap((device): TrackLight[] => {
    if (device.kind === 'adalight') {
      return [{ device, index: 0, number: ++number, light: null, own: null }];
    }
    const lights = device.startLights.map((light, index): TrackLight => ({
      device,
      index,
      number: ++number,
      light,
      own: null,
    }));
    if (device.kind === 'bepfe' && device.bepfeLight !== null) {
      const own = device.bepfeLight;
      lights.push({ device, index: lights.length, number: ++number, light: null, own });
    }
    return lights;
  });
}

/** Adds a start light without lamps to the device with the id `device`;
 * none beyond `MAX_START_LIGHTS` over all devices. */
export function addStartLight(form: TrackForm, device: string): TrackForm {
  if (trackLights(form).length >= MAX_START_LIGHTS) return form;
  return {
    ...form,
    devices: form.devices.map((d) =>
      d.id === device ? { ...d, startLights: [...d.startLights, newStartLight()] } : d,
    ),
  };
}

/** Removes start light `index` (from 0) of the device with the id
 * `device`. */
export function removeStartLight(form: TrackForm, device: string, index: number): TrackForm {
  return {
    ...form,
    devices: form.devices.map((d) =>
      d.id === device ? { ...d, startLights: d.startLights.filter((_, i) => i !== index) } : d,
    ),
  };
}

/** Whether a device of the kind has a clock of its own, so that it can
 * be the main device; every kind but the LED light has one. */
export function hasClock(kind: ConnectionKind): boolean {
  return CLOCKS[kind];
}

/** Which kinds of device have a clock (a kind the API adds and this
 * misses fails the type check). */
const CLOCKS = {
  simulator: true,
  cockpitxp_arduino_due: true,
  cockpitxp_usb_box: true,
  osrp_serial: true,
  osrp_tcp: true,
  osrp_ble: true,
  rpi_gpio: true,
  adalight: false,
  carrera_cu_serial: true,
  carrera_cu_ble: true,
  bepfe: true,
} satisfies Record<ConnectionKind, boolean>;

/** What a device id must look like, as the track schema states. */
export const DEVICE_ID = /^[a-z0-9][a-z0-9_-]{0,31}$/;

/** The devices: 1 to `MAX_DEVICES`, ids valid and unique, names not
 * blank and unique in any case, exactly one main device with a clock, at
 * most one simulator, each device's connection fields, and no two devices
 * on the same connection. */
export function deviceProblems(form: TrackForm): Problem[] {
  const problems: Problem[] = [];
  const devices = form.devices;
  if (devices.length < 1 || devices.length > MAX_DEVICES) {
    problems.push({ key: 'profiles.devices.problem.count', params: { max: MAX_DEVICES } });
  }
  const ids = new Set<string>();
  const names = new Set<string>();
  devices.forEach((device, index) => {
    const name = device.name.trim();
    if (!DEVICE_ID.test(device.id)) {
      problems.push({
        key: 'profiles.devices.problem.id',
        params: { id: device.id, device_id_chars: limitParams.device_id_chars },
      });
    } else if (ids.has(device.id)) {
      problems.push({ key: 'profiles.devices.problem.id_twice', params: { id: device.id } });
    }
    ids.add(device.id);
    if (name === '') {
      problems.push({ key: 'profiles.devices.problem.name', params: { number: index + 1 } });
    } else if (names.has(name.toLowerCase())) {
      problems.push({ key: 'profiles.devices.problem.name_twice', params: { name } });
    }
    names.add(name.toLowerCase());
  });
  const mains = devices.filter((device) => device.main);
  if (devices.length > 0 && mains.length !== 1) {
    problems.push({ key: 'profiles.devices.problem.main' });
  }
  for (const main of mains) {
    if (!hasClock(main.kind)) {
      problems.push({ key: 'profiles.devices.problem.main_clock', params: { device: main.name } });
    }
  }
  if (devices.filter((device) => device.kind === 'simulator').length > 1) {
    problems.push({ key: 'profiles.devices.problem.simulators' });
  }
  for (const device of devices) {
    if (isCarreraCu(device.kind) && !device.main) {
      problems.push({
        key: 'profiles.devices.problem.carrera_cu_main',
        params: { device: device.name.trim() || device.id },
      });
    }
  }
  for (const device of devices) problems.push(...connectionProblems(device));
  problems.push(...sharedConnections(devices));
  return problems;
}

/** What a device connects through, as far as two devices could clash on
 * it: the serial port, the USB box's number (any box when none is set),
 * the OSRP uid (by Bluetooth or the network alike), the network address
 * with its port or the Raspberry Pi's own pins; `null` for the simulator (reported apart) and for fields
 * still empty. */
function connectionTarget(device: DeviceForm): string | null {
  switch (device.kind) {
    case 'simulator':
      return null;
    case 'rpi_gpio':
      return 'gpio';
    case 'cockpitxp_usb_box':
      return `box:${device.boxNumber ?? 'any'}`;
    case 'carrera_cu_ble':
      return `cu-ble:${device.address.trim().toLowerCase() || 'any'}`;
    case 'osrp_ble':
      return uidTarget(device.uid);
    case 'osrp_tcp': {
      if (device.tcpBy === 'uid') return uidTarget(device.uid);
      const host = device.host.trim().toLowerCase();
      return host === '' ? null : `tcp:${host}:${device.tcpPort ?? OSRP_TCP_PORT}`;
    }
  }
  const port = device.port.trim();
  return hasPort(device.kind) && port !== '' ? `port:${plainPort(port)}` : null;
}

/** A serial port's name as the service compares two: a COM port in any
 * case and with or without `\\\\.\\` before it, and macOS's `/dev/tty.X` as
 * `/dev/cu.X`. */
function plainPort(port: string): string {
  const name = port.startsWith('\\\\.\\') ? port.slice(4) : port;
  return /^com\d+$/i.test(name) ? name.toUpperCase() : name.replace(/^\/dev\/tty\./, '/dev/cu.');
}

function uidTarget(uid: string): string | null {
  const trimmed = uid.trim().toUpperCase();
  return trimmed === '' ? null : `uid:${trimmed}`;
}

/** Each device on the same connection as one before it, naming both. */
function sharedConnections(devices: readonly DeviceForm[]): Problem[] {
  const problems: Problem[] = [];
  const first = new Map<string, DeviceForm>();
  for (const device of devices) {
    const target = connectionTarget(device);
    if (target === null) continue;
    const other = first.get(target);
    if (other) {
      problems.push({
        key: 'profiles.devices.problem.same_connection',
        params: { device: device.name.trim() || device.id, other: other.name.trim() || other.id },
      });
    } else {
      first.set(target, device);
    }
  }
  return problems;
}

/** What is missing from a device's connection fields: the Cockpit-XP
 * controller's port, the USB box's box number, an OSRP device's address
 * or uid; or a speed WLED lacks. */
export function connectionProblems(device: DeviceForm): Problem[] {
  const problems: Problem[] = [];
  const params = { device: device.name.trim() || device.id };
  if (hasPort(device.kind) && !device.port.trim()) {
    problems.push({ key: 'profiles.devices.problem.port', params });
  }
  if (device.kind === 'osrp_tcp') {
    if (device.tcpBy === 'uid') {
      if (!validUid(device.uid)) problems.push({ key: 'profiles.devices.problem.uid', params });
    } else {
      if (!validHost(device.host)) problems.push({ key: 'profiles.devices.problem.host', params });
      if (!validTcpPort(device.tcpPort)) {
        problems.push({ key: 'profiles.devices.problem.tcp_port', params });
      }
    }
  }
  if (device.kind === 'osrp_ble' && !validUid(device.uid)) {
    problems.push({ key: 'profiles.devices.problem.uid', params });
  }
  if (device.kind === 'carrera_cu_ble' && !validCuAddress(device.address)) {
    problems.push({ key: 'profiles.devices.problem.address', params });
  }
  if (device.kind === 'cockpitxp_usb_box' && !validBoxNumber(device.boxNumber)) {
    problems.push({ key: 'profiles.devices.problem.box_number', params });
  }
  if (device.kind === 'adalight' && device.switchWled && !wledBaud(device.baud)) {
    problems.push({ key: 'profiles.devices.problem.wled_baud', params });
  }
  return problems;
}

/** The start lights: at most `MAX_START_LIGHTS` over all devices, each
 * with at least one lamp (the form has room for no more than five reds),
 * an LED light also with a size and brightness the service takes, and none
 * on the relays of a Bepfe-Impulselektronik. */
export function lightProblems(form: TrackForm): Problem[] {
  const problems: Problem[] = [];
  const lights = trackLights(form);
  if (lights.length > MAX_START_LIGHTS) {
    problems.push({ key: 'profiles.lights.problem.count', params: { max: MAX_START_LIGHTS } });
  }
  for (const { device, number, light, own } of lights) {
    if (own !== null) continue;
    if (light !== null && device.kind === 'bepfe') {
      problems.push({
        key: 'profiles.lights.problem.bepfe',
        params: { number, device: device.name.trim() || device.id },
      });
    } else if (light === null) {
      const { brightness } = device.ledLight;
      if (ledSize(device.ledLight) === null) {
        problems.push({
          key: 'profiles.lights.problem.leds',
          params: { number, max: MAX_LEDS },
        });
      } else if (!hasLed(device.ledLight)) {
        problems.push({ key: 'profiles.lights.problem.no_led', params: { number } });
      }
      if (
        brightness === null ||
        !Number.isInteger(brightness) ||
        brightness < 1 ||
        brightness > 100
      ) {
        problems.push({ key: 'profiles.lights.problem.brightness', params: { number } });
      }
    } else if (!hasLamp(light))
      problems.push({ key: 'profiles.lights.problem.no_lamp', params: { number } });
  }
  return problems;
}
