// The page for testing a connector by hand: reading the settings typed in
// and writing its log, on screen and as a text file to download.

import type { ConnectorLogEntry } from './api';
import { pinText, type PinName } from './wiring';
import type { MessageKey, Params } from './i18n';

type Translate = (key: MessageKey, params?: Params) => string;

/** The most log entries the page keeps, as the service does. */
export const LOG_LIMIT = 5_000;
/** The highest input number a board may have. */
const MAX_INPUT = 128;

/** Whether the test can switch output `number` by hand: every output of
 * a controller that names no pins (the legacy ones), else only a pin that
 * can be nothing but an output, as the service sets up only those (one
 * that may be an input might have something wired to it). */
export function switchable(pins: PinName[], number: number): boolean {
  if (pins.length === 0) return true;
  const pin = pins.find((pin) => pin.number === number);
  return pin !== undefined && pin.output && !pin.input;
}

/** Input numbers typed as `1, 2 5`; `null` if one is no input number or
 * comes twice. */
export function parseInputs(text: string): number[] | null {
  const parts = text.split(/[\s,;]+/).filter((part) => part !== '');
  const numbers: number[] = [];
  for (const part of parts) {
    if (!/^\d+$/.test(part)) return null;
    const number = Number(part);
    if (number < 1 || number > MAX_INPUT || numbers.includes(number)) return null;
    numbers.push(number);
  }
  return numbers;
}

/** The log with `entries` added, keeping the newest `LOG_LIMIT`. A new
 * test numbers on from where the last one stopped, but the service may
 * have started again: entries older than the log's end start it anew. */
export function appendLog(
  log: ConnectorLogEntry[],
  entries: ConnectorLogEntry[],
): ConnectorLogEntry[] {
  if (entries.length === 0) return log;
  const last = log.at(-1);
  const base = last !== undefined && entries[0].seq <= last.seq ? [] : log;
  const next = [...base, ...entries];
  return next.length > LOG_LIMIT ? next.slice(next.length - LOG_LIMIT) : next;
}

export type LogTone = 'event' | 'input' | 'raw' | 'info' | 'alert';

export interface LogLine {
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
  const pad = (value: number, width: number) => String(value).padStart(width, '0');
  return `${pad(minutes, 2)}:${pad(seconds, 2)}.${pad(ms % 1_000, 3)}`;
}

/** One log entry as a line. */
export function logLine(entry: ConnectorLogEntry, t: Translate, pins: PinName[] = []): LogLine {
  const time = (entry.since_start_ms / 1_000).toFixed(3);
  const at = 'at_ms' in entry ? clockText(entry.at_ms) : null;
  const line = (text: string, tone: LogTone): LogLine => ({ time, clock: at, text, tone });
  const lane = (index: number) => t('lane.name', { number: index + 1 });
  switch (entry.kind) {
    case 'connecting':
      if (entry.controller === 'legacy_usb_box') {
        return line(
          entry.box_number === null
            ? t('controller.connecting_box_any')
            : t('controller.connecting_box', { box: entry.box_number }),
          'info',
        );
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
      return line(
        entry.button !== null
          ? t('connector_test.log.chaos_button', { number: entry.button + 1 })
          : entry.lane !== null
            ? t('connector_test.log.chaos_lane', { lane: lane(entry.lane) })
            : t('connector_test.log.chaos'),
        'event',
      );
    case 'chaos_released':
      return line(t('connector_test.log.chaos_released', { number: entry.button + 1 }), 'event');
    case 'inputs': {
      const changed = entry.changed
        .map((pin) => `${pinText(pins, pin.input)}→${pin.high ? 'H' : 'L'}`)
        .join(' ');
      return line(t('connector_test.log.inputs', { pins: changed }), 'input');
    }
    case 'events_lost':
      return line(t('connector_test.log.events_lost', { count: entry.count }), 'alert');
    case 'power_cut':
      return line(t('connector_test.log.power_cut'), 'alert');
    case 'sent':
      return line(`→ ${entry.hex}`, 'raw');
    case 'received':
      return line(`← ${entry.hex}`, 'raw');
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
