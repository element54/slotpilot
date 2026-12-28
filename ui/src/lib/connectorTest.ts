// The page for testing a connector by hand: what it asks the service to
// connect, the pin table (what each pin can be and is set up as, its level)
// and the log, on screen and as a text file to download.

import type {
  ConnectorLogEntry,
  ConnectorTestSpec,
  ConnectorTestStatus,
  TrackConnectionFile,
  TrackController,
} from './api';
import { controllerKindKey } from './controller';
import {
  connectionKinds,
  controllerFile,
  currentConnection,
  type ConnectionForm,
} from './controllerConnection';
import { pageUrl } from './menu';
import { DEVICE_ID, connectionFormFrom } from './profiles';
import type { components } from './api-types';
import { pad } from './format';
import { pinCells, pinText, type PinName } from './wiring';
import type { Translate } from './i18n';
import { laneNumber } from './lanes';

/** The most log entries the page keeps, as the service does. */
export const LOG_LIMIT = 5_000;
type Schemas = components['schemas'];
type PinMode = Schemas['TestPinMode'];
type PinPull = Schemas['TestPinPull'];

/** A device of a track profile to test, as the track profile editor hands
 * it to the connector test page: its id and name, its connection as the
 * profile names it, and the track's lanes (for the simulator). */
export interface DeviceTest {
  device: string;
  name: string;
  connection: TrackController;
  lanes: number;
}

/** The address of the connector test page with `test` chosen. */
export function deviceTestUrl(test: DeviceTest): string {
  const params = new URLSearchParams({
    device: test.device,
    name: test.name,
    connection: JSON.stringify(test.connection),
    lanes: String(test.lanes),
  });
  return `${pageUrl('connector_test')}?${params}`;
}

/** The device to test that an address's query names (`deviceTestUrl`);
 * `null` for none or one that does not read as such. */
export function deviceTestFrom(search: string): DeviceTest | null {
  const params = new URLSearchParams(search);
  const device = params.get('device');
  const raw = params.get('connection');
  const lanes = Number(params.get('lanes') ?? '');
  if (device === null || !DEVICE_ID.test(device) || raw === null) return null;
  if (!Number.isInteger(lanes) || lanes < 1) return null;
  let connection: unknown;
  try {
    connection = JSON.parse(raw);
  } catch {
    return null;
  }
  if (typeof connection !== 'object' || connection === null || !('kind' in connection)) {
    return null;
  }
  // An address kept from before may name an older kind.
  const current = currentConnection(connection as TrackConnectionFile);
  if (!(connectionKinds as readonly unknown[]).includes(current.kind)) return null;
  return {
    device,
    name: params.get('name') ?? device,
    connection: current,
    lanes,
  };
}

/** Whether the fields still name the device to test, as filled in from it. */
export function namesDevice(form: ConnectionForm, test: DeviceTest | null): boolean {
  if (test === null) return false;
  const named = controllerFile(connectionFormFrom(test.connection));
  return JSON.stringify(controllerFile(form)) === JSON.stringify(named);
}

/** What the service is asked to test: the connection the fields name, as
 * a track profile's device names it, with `lanes` for the simulator only.
 * While the fields name the device `test` of a track profile, its whole
 * connection (with the simulator's options) and its id. */
export function testSpec(
  form: ConnectionForm,
  lanes: number,
  raw: boolean,
  test: DeviceTest | null = null,
): ConnectorTestSpec {
  const named = namesDevice(form, test) ? test : null;
  const connection = named?.connection ?? controllerFile(form);
  const device = named ? { device: named.device } : {};
  return connection.kind === 'simulator'
    ? { connection, lanes, ...device, raw }
    : { connection, ...device, raw };
}

/** The fields as the test the status is about was started with, so that a
 * page opened anew shows what runs; `null` before any test. */
export function testedFields(
  status: Pick<ConnectorTestStatus, 'connection'>,
): ConnectionForm | null {
  return status.connection === null ? null : connectionFormFrom(status.connection);
}

/** A row of the pin table: what a pin can be set up as, what it is and its
 * level now. */
export interface PinRow {
  /** Unique in the table: a Cockpit-XP controller numbers inputs and outputs
   * apart. */
  key: string;
  number: number;
  label: string | null;
  /** What it can be set up as; just what it is when `fixed`. */
  modes: PinMode[];
  /** The pull resistors it offers as an input; empty when `fixed`. */
  pulls: PinPull[];
  mode: PinMode;
  pull: PinPull;
  /** Its level now; `null` while it is not set up. */
  high: boolean | null;
  /** A Cockpit-XP controller's pin, which is what it is. */
  fixed: boolean;
}

/** How pins are to be set up, as the page has them before sending. */
export type PinDraft = Record<number, { mode: PinMode; pull: PinPull }>;

/** The pin table: an OSRP device's pins as the test set them up, else a
 * Cockpit-XP controller's inputs and then its outputs, fixed. */
export function pinRows(status: Pick<ConnectorTestStatus, 'pin_setup' | 'pins' | 'io'>): PinRow[] {
  const io = status.io;
  if (io === null) return [];
  if (status.pin_setup.length > 0) {
    return status.pin_setup.map((pin) => {
      const modes: PinMode[] = ['off'];
      if (pin.input) modes.push('input');
      if (pin.output) modes.push('output');
      const pulls: PinPull[] = [];
      if (pin.input) {
        pulls.push('none');
        if (pin.pull_up) pulls.push('up');
        if (pin.pull_down) pulls.push('down');
      }
      const levels = pin.mode === 'input' ? io.inputs : pin.mode === 'output' ? io.outputs : [];
      return {
        key: `p${pin.number}`,
        number: pin.number,
        label: pin.label,
        modes,
        pulls,
        mode: pin.mode,
        pull: pin.pull,
        high: levels[pin.number - 1] ?? null,
        fixed: false,
      };
    });
  }
  const fixed = (mode: 'input' | 'output', levels: boolean[], prefix: string): PinRow[] =>
    pinCells(levels, status.pins, mode).map(({ number, high, label }) => ({
      key: `${prefix}${number}`,
      number,
      label,
      modes: [mode],
      pulls: [],
      mode,
      pull: 'none',
      high,
      fixed: true,
    }));
  return [...fixed('input', io.inputs, 'in'), ...fixed('output', io.outputs, 'out')];
}

/** The pull a pin gets when it becomes an input: up where it can be. */
export function defaultPull(row: PinRow): PinPull {
  return row.pulls.includes('up') ? 'up' : 'none';
}

/** Every pin that can be set up, as changed in `draft` or as it is. */
export function pinChoices(rows: PinRow[], draft: PinDraft): Schemas['TestPinChoice'][] {
  return rows
    .filter((row) => !row.fixed)
    .map((row) => {
      const { mode, pull } = draft[row.number] ?? row;
      return { number: row.number, mode, pull };
    });
}

/** Whether `draft` sets up some pin otherwise than it is. */
export function pinsChanged(rows: PinRow[], draft: PinDraft): boolean {
  return rows.some((row) => {
    const wanted = draft[row.number];
    return (
      !row.fixed && wanted !== undefined && (wanted.mode !== row.mode || wanted.pull !== row.pull)
    );
  });
}

/** The log with `entries` added, keeping the newest `LOG_LIMIT`. Entries
 * it already has are dropped; only when the service started anew
 * (`startedAnew`), numbering from scratch, does the log start again. A new
 * test numbers on from where the last one stopped. */
export function appendLog(
  log: ConnectorLogEntry[],
  entries: ConnectorLogEntry[],
  anew = false,
): ConnectorLogEntry[] {
  const last = anew ? undefined : log.at(-1);
  const fresh = last === undefined ? entries : entries.filter((entry) => entry.seq > last.seq);
  if (!anew && fresh.length === 0) return log;
  const next = anew ? fresh : [...log, ...fresh];
  return next.length > LOG_LIMIT ? next.slice(next.length - LOG_LIMIT) : next;
}

/** Whether the service started anew since the page asked for entries from
 * `asked` on: it then answers with a cursor `next` before that, as it
 * numbers from scratch. */
export function startedAnew(asked: number, next: number): boolean {
  return next < asked;
}

type LogTone = 'event' | 'input' | 'raw' | 'info' | 'alert';

interface LogLine {
  /** Seconds since the test started, host time. */
  time: string;
  /** The controller clock, if the entry has one. */
  clock: string | null;
  text: string;
  tone: LogTone;
}

/** Controller time as `01:01.234`. */
function clockText(ms: number): string {
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.floor((ms % 60_000) / 1_000);
  return `${pad(minutes)}:${pad(seconds)}.${pad(ms % 1_000, 3)}`;
}

/** One log entry as a line. */
export function logLine(entry: ConnectorLogEntry, t: Translate, pins: PinName[] = []): LogLine {
  const time = (entry.since_start_ms / 1_000).toFixed(3);
  const at = 'at_ms' in entry ? clockText(entry.at_ms) : null;
  const line = (text: string, tone: LogTone): LogLine => ({ time, clock: at, text, tone });
  const lane = (index: number) => laneNumber(t, index + 1);
  switch (entry.kind) {
    case 'connecting':
      if (entry.controller === 'cockpitxp_usb_box') {
        return line(
          entry.box_number === null
            ? t('controller.connecting_box_any')
            : t('controller.connecting_box', { box: entry.box_number }),
          'info',
        );
      }
      if (entry.controller === 'rpi_gpio') {
        const device = t(controllerKindKey(entry.controller));
        return line(t('controller.connecting_kind', { device }), 'info');
      }
      if (entry.port !== null)
        return line(t('connector_test.log.connecting', { port: entry.port }), 'info');
      return line(t('connector_test.log.starting'), 'info');
    case 'connected':
      return line(
        entry.inputs + entry.outputs === 0
          ? t('connector_test.log.ready')
          : entry.box_number !== null
            ? t('connector_test.log.connected_box', {
                box: entry.box_number,
                inputs: entry.inputs,
                outputs: entry.outputs,
              })
            : t('connector_test.log.connected', { inputs: entry.inputs, outputs: entry.outputs }),
        'info',
      );
    case 'failed': {
      const reason = t(`controller.error.${entry.error ?? 'io'}`);
      const detail = entry.detail === null ? '' : ` (${entry.detail})`;
      return line(t('connector_test.log.failed', { reason }) + detail, 'alert');
    }
    case 'lost': {
      const detail = entry.detail === null ? '' : ` (${entry.detail})`;
      return line(t('connector_test.log.lost') + detail, 'alert');
    }
    case 'stopped':
      return line(
        t(entry.idle ? 'connector_test.log.stopped_idle' : 'connector_test.log.stopped'),
        'info',
      );
    case 'pass':
      return line(t('connector_test.log.pass', { lane: lane(entry.lane) }), 'event');
    case 'leave':
      return line(t('connector_test.log.leave', { lane: lane(entry.lane) }), 'event');
    case 'chaos':
      return line(t('connector_test.log.chaos_lane', { lane: lane(entry.lane) }), 'event');
    case 'inputs': {
      const changed = entry.changed
        .map((pin) => `${pinText(pins, pin.input, 'input')}→${pin.high ? 'H' : 'L'}`)
        .join(' ');
      return line(t('connector_test.log.inputs', { pins: changed }), 'input');
    }
    case 'events_lost':
      return line(t('connector_test.log.events_lost', { count: entry.count }), 'alert');
    case 'sent':
      return line(`→ ${entry.hex}`, 'raw');
    case 'received':
      return line(`← ${entry.hex}`, 'raw');
    case 'pins_changed':
      return line(t('connector_test.log.pins_changed'), 'info');
    case 'sector':
      return line(
        t('connector_test.log.sector', { lane: lane(entry.lane), point: entry.sector }),
        'event',
      );
    case 'key':
      return line(t('connector_test.log.key'), 'event');
    case 'start_lights':
      return line(t('connector_test.log.start_lights', { red: entry.red }), 'event');
    case 'lights_out':
      return line(t('connector_test.log.lights_out'), 'event');
    case 'false_start':
      return line(t('connector_test.log.false_start'), 'event');
    case 'fuel_mode':
      return line(
        `${t(`control_unit.fuel_mode.${entry.mode}`)} · ${t(
          entry.pit_lane ? 'control_unit.pit_lane' : 'control_unit.no_pit_lane',
        )}`,
        'info',
      );
    case 'fuel':
      return line(
        t('connector_test.log.fuel', { lane: lane(entry.lane), level: entry.level }),
        'event',
      );
    case 'pit_lane':
      return line(
        t(entry.in_pit ? 'connector_test.log.pit_in' : 'connector_test.log.pit_out', {
          lane: lane(entry.lane),
        }),
        'event',
      );
    case 'unknown_message':
      return line(t('connector_test.log.unknown_message', { text: entry.text }), 'alert');
    case 'refused':
      return line(t('connector_test.log.refused', { sent: entry.sent }), 'alert');
    case 'messages_dropped':
      return line(t('connector_test.log.messages_dropped'), 'info');
    case 'box_chaos':
      return line(t('connector_test.log.box_chaos', { from: entry.from, to: entry.to }), 'event');
    case 'bridge':
      return line(
        t(entry.on ? 'connector_test.log.bridge_on' : 'connector_test.log.bridge_off'),
        entry.on ? 'alert' : 'info',
      );
    case 'outputs':
      return line(
        entry.outputs === null
          ? t('connector_test.log.outputs_back')
          : t('connector_test.log.outputs', {
              pins: entry.outputs.map((high) => (high ? 'H' : 'L')).join(''),
            }),
        'info',
      );
  }
}

/** The whole log as text, one tab-separated line per entry. */
export function logText(entries: ConnectorLogEntry[], t: Translate, pins: PinName[] = []): string {
  return entries
    .map((entry) => {
      const line = logLine(entry, t, pins);
      return `${line.time}\t${line.clock ?? ''}\t${line.text}\n`;
    })
    .join('');
}
