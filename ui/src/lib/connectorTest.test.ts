import { describe, expect, it } from 'vitest';
import type { ConnectorLogEntry } from './api';
import { appendLog, logLine, logText, parseInputs, switchable, LOG_LIMIT } from './connectorTest';
import { translate } from './i18n';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const entry = (seq: number, item: Partial<ConnectorLogEntry> & { kind: string }) =>
  ({ seq, since_start_ms: seq * 10, ...item }) as ConnectorLogEntry;

describe('switchable', () => {
  const pin = (number: number, input: boolean, output: boolean) => ({
    number,
    label: `P${number}`,
    input,
    output,
  });

  it('switches every output of a controller that names no pins', () => {
    expect(switchable([], 3)).toBe(true);
  });

  it('switches only the pins that can be nothing but outputs', () => {
    const pins = [pin(4, true, false), pin(5, true, true), pin(49, false, true)];
    expect(switchable(pins, 49)).toBe(true);
    expect(switchable(pins, 5)).toBe(false);
    expect(switchable(pins, 4)).toBe(false);
    expect(switchable(pins, 50)).toBe(false);
  });
});

describe('parseInputs', () => {
  it('reads input numbers separated by commas or spaces', () => {
    expect(parseInputs('1, 2 5')).toEqual([1, 2, 5]);
    expect(parseInputs('  ')).toEqual([]);
  });

  it('refuses what is no input number', () => {
    expect(parseInputs('1, x')).toBeNull();
    expect(parseInputs('0')).toBeNull();
    expect(parseInputs('129')).toBeNull();
    expect(parseInputs('1.5')).toBeNull();
  });

  it('refuses an input given twice', () => {
    expect(parseInputs('3, 3')).toBeNull();
  });
});

describe('appendLog', () => {
  it('keeps the newest entries up to the limit', () => {
    const old = Array.from({ length: LOG_LIMIT }, (_, seq) =>
      entry(seq, { kind: 'lost', detail: null }),
    );
    const next = appendLog(old, [entry(LOG_LIMIT, { kind: 'lost', detail: null })]);
    expect(next).toHaveLength(LOG_LIMIT);
    expect(next[0].seq).toBe(1);
    expect(next.at(-1)!.seq).toBe(LOG_LIMIT);
  });

  it('starts again when a new test begins', () => {
    const old = [entry(5, { kind: 'lost', detail: null })];
    const connecting = {
      kind: 'connecting',
      controller: 'simulator',
      port: null,
      box_number: null,
    } as const;
    expect(appendLog(old, [entry(0, connecting)])).toEqual([entry(0, connecting)]);
  });
});

describe('logLine', () => {
  it('writes passes with lane numbers from 1 and the controller time', () => {
    expect(logLine(entry(1, { kind: 'pass', lane: 0, at_ms: 61_234 }), t)).toEqual({
      time: '0.010',
      clock: '01:01.234',
      text: 'Lane 1: pass',
      tone: 'event',
    });
  });

  it('writes input changes as H and L', () => {
    const line = logLine(
      entry(2, {
        kind: 'inputs',
        changed: [
          { input: 2, high: false },
          { input: 8, high: true },
        ],
        at_ms: 1_000,
      }),
      t,
    );
    expect(line.text).toBe('Inputs: 2→L 8→H');
    expect(line.tone).toBe('input');
  });

  it('names the inputs the controller names', () => {
    const pins = [{ number: 4, label: 'DI1', input: true, output: false }];
    const changed = { kind: 'inputs' as const, changed: [{ input: 4, high: false }], at_ms: 0 };
    expect(logLine(entry(2, changed), t, pins).text).toBe('Inputs: 4 (DI1)→L');
  });

  it('writes raw bytes as hex, without a controller time', () => {
    expect(logLine(entry(3, { kind: 'sent', hex: '49' }), t)).toEqual({
      time: '0.030',
      clock: null,
      text: '→ 49',
      tone: 'raw',
    });
    expect(logLine(entry(4, { kind: 'received', hex: '49 0f' }), t).text).toBe('← 49 0f');
  });

  it('names chaos buttons from 1', () => {
    expect(logLine(entry(1, { kind: 'chaos', button: 0, lane: null, at_ms: 0 }), t).text).toBe(
      'Chaos button 1 pressed',
    );
    expect(logLine(entry(1, { kind: 'chaos', button: null, lane: 1, at_ms: 0 }), t).text).toBe(
      'Lane 2: chaos button pressed',
    );
  });

  it('marks failures', () => {
    const line = logLine(entry(1, { kind: 'failed', error: 'no_answer', detail: 'timed out' }), t);
    expect(line.tone).toBe('alert');
    expect(line.text).toBe('Could not connect: the controller does not answer. (timed out)');
  });

  it('says why a connection was lost, if known', () => {
    const lost = t('connector_test.log.lost');
    const line = logLine(entry(1, { kind: 'lost', detail: 'no answer to 5 requests in a row' }), t);
    expect(line.tone).toBe('alert');
    expect(line.text).toBe(`${lost} (no answer to 5 requests in a row)`);
    expect(logLine(entry(2, { kind: 'lost', detail: null }), t).text).toBe(lost);
  });
});

describe('logLine for the USB box', () => {
  it('names the box by its number, once known', () => {
    const connecting = { kind: 'connecting', controller: 'legacy_usb_box', port: null } as const;
    expect(logLine(entry(0, { ...connecting, box_number: 2 }), t).text).toBe(
      'Connecting to Legacy USB-Box 2 …',
    );
    expect(logLine(entry(0, { ...connecting, box_number: null }), t).text).toBe(
      'Connecting to the Legacy USB-Box …',
    );
    expect(
      logLine(entry(1, { kind: 'connected', inputs: 8, outputs: 8, box_number: 3 }), t).text,
    ).toBe('Connected to Legacy USB-Box 3: 8 inputs, 8 outputs.');
  });
});

describe('logText', () => {
  it('writes one line per entry for the download', () => {
    const text = logText(
      [
        entry(0, {
          kind: 'connecting',
          controller: 'legacy_arduino_due',
          port: '/dev/ttyACM0',
          box_number: null,
        }),
        entry(1, { kind: 'pass', lane: 1, at_ms: 1_500 }),
      ],
      t,
    );
    expect(text).toBe('0.000\t\tConnecting to /dev/ttyACM0 …\n0.010\t00:01.500\tLane 2: pass\n');
  });
});
