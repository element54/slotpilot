// Reading the pins of a device the track profile editor's form names,
// connected or not (the button in the devices table, DevicesPanel.svelte):
// which devices can be asked, what the button says, what came of it, and
// the answers kept for the form beside the pins the service saw last.

import { ApiError, failureText, type Api, type DevicePins, type KnownPins } from './api';
import { connectionValid, type ConnectionKind } from './controllerConnection';
import de from './i18n/de';
import type { MessageKey, Translate } from './i18n';
import { fail, ok, type Outcome } from './notice';
import { isOsrp } from './osrp';
import { connectionFile, connectionProblems, type DeviceForm } from './profiles';
import type { PinsQuery } from './wiring';

/** The device being asked. */
export interface Reading {
  id: string;
  name: string;
}

const nameOf = (device: DeviceForm) => device.name.trim() || device.id;

/** Whether the pins of `device` can be read: its kind is among `kinds`,
 * those the service says it can ask (`reads_pins` of `ServiceHost`). */
export function canReadPins(
  device: Pick<DeviceForm, 'kind'>,
  kinds: readonly ConnectionKind[],
): boolean {
  return kinds.includes(device.kind);
}

/** The button of `device` while `reading` is asked (`null`: none is). One
 * device is asked at a time, as the service does. */
export function readPinsButton(
  device: DeviceForm,
  reading: Reading | null,
  t: Translate,
): { label: string; disabled: boolean; busy: boolean } {
  if (reading !== null) {
    const label = t('profiles.devices.reading_pins', { name: reading.name });
    return { label, disabled: true, busy: reading.id === device.id };
  }
  if (!connectionValid(device)) {
    const [problem] = connectionProblems(device);
    const reason = problem === undefined ? '' : t(problem.key, problem.params);
    const label = t('profiles.devices.read_pins_missing', { reason }).trim();
    return { label, disabled: true, busy: false };
  }
  const label = t('profiles.devices.read_pins', { name: nameOf(device) });
  return { label, disabled: false, busy: false };
}

/** What `device` said, in short: how many inputs and outputs it has and
 * its firmware. The pins of an OSRP device may be able to be either; the
 * inputs and outputs of other devices are pins of their own. */
export function pinsReadText(
  device: DeviceForm,
  answer: Pick<DevicePins, 'pins' | 'firmware'>,
  t: Translate,
): string {
  const { pins, firmware } = answer;
  const inputs = pins.filter((pin) => pin.input).length;
  const outputs = pins.filter((pin) => pin.output).length;
  const either = isOsrp(device.kind) ? pins.filter((pin) => pin.input && pin.output).length : 0;
  const counted = [
    inputs === 0
      ? t('profiles.devices.pins_read.no_inputs')
      : t('profiles.devices.pins_read.inputs', { count: inputs }),
    outputs === 0
      ? t('profiles.devices.pins_read.no_outputs')
      : t('profiles.devices.pins_read.outputs', { count: outputs }),
  ].join(', ');
  const parts = [
    either === 0
      ? counted
      : `${counted} (${t('profiles.devices.pins_read.either', { count: either })})`,
  ];
  if (firmware) parts.push(t('profiles.devices.pins_read.firmware', { firmware }));
  return `${nameOf(device)}: ${parts.join(', ')}`;
}

/** Why `device` was not read: what kept the service from it as for a
 * connection that fails, else the refusal. */
function failure(
  device: DeviceForm,
  error: unknown,
  t: Translate,
  onloginchange: () => void,
): string {
  const cause = error instanceof ApiError ? error.details.reason : undefined;
  const key = `controller.error.${cause}`;
  const reason =
    error instanceof ApiError && error.code === 'device_not_read' && key in de
      ? t(key as MessageKey)
      : failureText(error, t, onloginchange);
  return t('profiles.devices.pins_not_read', { name: nameOf(device), reason });
}

/** What tells one connection from another. */
const connectionKey = (device: DeviceForm) => JSON.stringify(connectionFile(device));

/** Asks devices for their pins and keeps the answers for the form: each
 * for its device, as long as the device's connection stays as it was
 * asked. The form itself is never changed. */
export class PinReader {
  /** The device being asked, `null` while none is. */
  reading = $state.raw<Reading | null>(null);
  /** What came of the last one. */
  notice = $state.raw<Outcome | null>(null);
  /** The answers by device id, with the connection each came over. */
  private answers = $state.raw<Readonly<Record<string, { over: string; pins: DevicePins }>>>({});
  /** The connection asked now; `null` once its answer is not wanted. */
  private asked: string | null = null;

  constructor(
    private readonly api: Pick<Api, 'readPins'>,
    private readonly t: Translate,
    private readonly onloginchange: () => void = () => {},
  ) {}

  async read(device: DeviceForm): Promise<void> {
    if (this.reading !== null) return;
    // The form may change while the device is asked.
    const asked = $state.snapshot(device) as DeviceForm;
    const over = connectionKey(asked);
    this.reading = { id: asked.id, name: nameOf(asked) };
    this.notice = null;
    this.asked = over;
    try {
      const pins = await this.api.readPins(connectionFile(asked));
      if (this.asked === null) return;
      this.answers = { ...this.answers, [asked.id]: { over, pins } };
      this.notice = ok(pinsReadText(asked, pins, this.t));
    } catch (error) {
      if (this.asked === null) return;
      this.notice = fail(failure(asked, error, this.t, this.onloginchange));
    } finally {
      this.reading = null;
      this.asked = null;
    }
  }

  /** The devices as the form has them now: an answer for one whose
   * connection is another, or that is gone, is dropped for good. */
  follow(devices: readonly DeviceForm[]): void {
    const now = new Map(devices.map((device) => [device.id, connectionKey(device)]));
    const kept = Object.entries(this.answers).filter(([id, { over }]) => now.get(id) === over);
    if (kept.length < Object.keys(this.answers).length) this.answers = Object.fromEntries(kept);
    if (this.reading !== null && now.get(this.reading.id) !== this.asked) this.asked = null;
  }

  /** The form was closed. */
  clear(): void {
    this.answers = {};
    this.notice = null;
    this.asked = null;
  }

  /** `known`, the pins the service saw last (asked for with `queries`),
   * with the answers in their place. Newer ones of the service stay, e.g.
   * after a connector test in another tab; but not those it only has for
   * the saved track profile, which may be of the device used before. */
  over(
    devices: readonly DeviceForm[],
    known: Readonly<Record<string, KnownPins>>,
    queries: Readonly<Record<string, PinsQuery>>,
  ): Record<string, KnownPins> {
    const merged = { ...known };
    for (const device of devices) {
      const answer = this.answers[device.id];
      if (answer === undefined || answer.over !== connectionKey(device)) continue;
      const query = queries[device.id];
      const named = query?.port !== undefined || (query?.device !== undefined && !query.track);
      const last = known[device.id];
      if (named && last !== undefined && last.seen_at_s > answer.pins.seen_at_s) continue;
      merged[device.id] = answer.pins;
    }
    return merged;
  }
}
