import { describe, expect, it } from 'vitest';
import type { ConnectorLogEntry, ConnectorTestStatus, TrackController } from './api';
import {
  appendLog,
  startedAnew,
  defaultPull,
  logLine,
  logText,
  pinChoices,
  pinRows,
  pinsChanged,
  testSpec,
  testedFields,
  deviceTestFrom,
  deviceTestUrl,
  namesDevice,
  type DeviceTest,
  type PinRow,
  LOG_LIMIT,
} from './connectorTest';
import { translate } from './i18n';
import { connectionFile, connectionFormFrom, newDeviceForm } from './profiles';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

const entry = (seq: number, item: Partial<ConnectorLogEntry> & { kind: string }) =>
  ({ seq, since_start_ms: seq * 10, ...item }) as ConnectorLogEntry;

describe('testSpec', () => {
  const fields = {
    port: ' /dev/ttyACM0 ',
    boxNumber: null,
    tcpBy: 'uid' as const,
    host: '',
    tcpPort: null,
    uid: '',
    address: '',
    bepfeRelays: 'standard' as const,
    bepfeLight: null,
  };

  it('sends the controller as a track profile names it', () => {
    expect(testSpec({ ...fields, kind: 'cockpitxp_arduino_due' }, 2, true)).toEqual({
      connection: { kind: 'cockpitxp_arduino_due', port: '/dev/ttyACM0' },
      raw: true,
    });
  });

  it('gives lanes to the simulator only', () => {
    expect(testSpec({ ...fields, kind: 'simulator' }, 3, false)).toEqual({
      connection: { kind: 'simulator' },
      lanes: 3,
      raw: false,
    });
    expect(testSpec({ ...fields, kind: 'cockpitxp_usb_box' }, 3, false)).not.toHaveProperty(
      'lanes',
    );
  });
});

describe('testing a Bepfe-Impulselektronik', () => {
  const box = {
    ...newDeviceForm('box', 'Box', 'bepfe'),
    port: 'COM3',
    bepfeRelays: 'classic' as const,
    bepfeLight: 'red_green' as const,
  };
  const test: DeviceTest = {
    device: 'box',
    name: 'Box',
    connection: connectionFile(box),
    lanes: 2,
  };

  it('takes its relays and start light along, also through the address', () => {
    const url = deviceTestUrl(test);
    const read = deviceTestFrom(url.slice(url.indexOf('?')));
    expect(read).toEqual(test);
    const fields = connectionFormFrom(read!.connection);
    expect(namesDevice(fields, read)).toBe(true);
    expect(testSpec(fields, 2, false, read)).toEqual({
      connection: { kind: 'bepfe', port: 'COM3', relays: 'classic', start_light: 'red_green' },
      device: 'box',
      raw: false,
    });
  });

  it('tests the relays entered once they differ from the profile', () => {
    const other = { ...box, bepfeRelays: 'standard' as const };
    expect(namesDevice(other, test)).toBe(false);
    expect(testSpec(other, 2, false, test)).toEqual({
      connection: { kind: 'bepfe', port: 'COM3', start_light: 'red_green' },
      raw: false,
    });
  });
});

describe('testedFields', () => {
  const status = (connection: TrackController | null) => ({ connection }) as ConnectorTestStatus;

  it('has none before any test', () => {
    expect(testedFields(status(null))).toBeNull();
  });

  it('fills in every setting the test was started with', () => {
    expect(
      testedFields(
        status({
          kind: 'bepfe',
          port: 'COM3',
          relays: 'classic',
          start_light: 'four_reds_green',
        }),
      ),
    ).toMatchObject({
      kind: 'bepfe',
      port: 'COM3',
      bepfeRelays: 'classic',
      bepfeLight: 'four_reds_green',
    });
  });

  it.each<TrackController>([
    { kind: 'simulator' },
    { kind: 'cockpitxp_arduino_due', port: 'COM3' },
    { kind: 'cockpitxp_usb_box' },
    { kind: 'cockpitxp_usb_box', box_number: 7 },
    { kind: 'osrp_serial', port: 'COM3' },
    { kind: 'osrp_tcp', host: '192.168.1.20' },
    { kind: 'osrp_tcp', host: '192.168.1.20', port: 7000 },
    { kind: 'osrp_tcp', uid: '7C1F' },
    { kind: 'osrp_ble', uid: '7C1F' },
    { kind: 'rpi_gpio' },
    { kind: 'carrera_cu_serial', port: 'COM3' },
    { kind: 'carrera_cu_ble' },
    { kind: 'carrera_cu_ble', address: 'AA:BB' },
    { kind: 'bepfe', port: 'COM3' },
  ])('gives back the connection $kind as it was', (connection) => {
    const fields = testedFields(status(connection))!;
    expect(testSpec(fields, 2, false).connection).toEqual(connection);
  });
});

describe('testing a device of a track profile', () => {
  const relays = {
    ...newDeviceForm('relays', 'Relays', 'osrp_serial'),
    port: 'COM4',
  };
  const test: DeviceTest = {
    device: 'relays',
    name: 'Relays',
    connection: connectionFile(relays),
    lanes: 4,
  };

  it('goes to the connector test with the device in the address', () => {
    const url = deviceTestUrl(test);
    expect(url.startsWith('/connector-test?')).toBe(true);
    expect(deviceTestFrom(url.slice(url.indexOf('?')))).toEqual(test);
  });

  it('reads an address kept from before the kinds were called Cockpit-XP', () => {
    const query = new URLSearchParams({
      device: 'box',
      name: 'Box',
      connection: JSON.stringify({ kind: 'legacy_usb_box', box_number: 2 }),
      lanes: '2',
    });
    expect(deviceTestFrom(`?${query}`)?.connection).toEqual({
      kind: 'cockpitxp_usb_box',
      box_number: 2,
    });
  });

  it('reads no device from an address without one or with nonsense', () => {
    expect(deviceTestFrom('')).toBeNull();
    expect(deviceTestFrom('?device=relays&connection=nope&lanes=2')).toBeNull();
    expect(
      deviceTestFrom('?device=Bad%20Id&connection=%7B%22kind%22%3A%22simulator%22%7D&lanes=2'),
    ).toBeNull();
    expect(
      deviceTestFrom('?device=x&connection=%7B%22kind%22%3A%22toaster%22%7D&lanes=2'),
    ).toBeNull();
    expect(
      deviceTestFrom('?device=x&connection=%7B%22kind%22%3A%22simulator%22%7D&lanes=0'),
    ).toBeNull();
  });

  it('sends the whole connection and the device while the fields name it', () => {
    const form = connectionFormFrom(test.connection);
    expect(namesDevice(form, test)).toBe(true);
    expect(testSpec(form, 2, false, test)).toEqual({
      connection: { kind: 'osrp_serial', port: 'COM4' },
      device: 'relays',
      raw: false,
    });
  });

  it('tests what is typed once the fields name another connection', () => {
    const form = { ...connectionFormFrom(test.connection), port: 'COM5' };
    expect(namesDevice(form, test)).toBe(false);
    expect(testSpec(form, 2, false, test)).toEqual({
      connection: { kind: 'osrp_serial', port: 'COM5' },
      raw: false,
    });
  });

  it('gives the simulator of a track profile its options and lanes', () => {
    const simulator = { ...newDeviceForm('sim', 'Simulator', 'simulator'), simHalts: true };
    const sim: DeviceTest = {
      device: 'sim',
      name: 'Simulator',
      connection: connectionFile(simulator),
      lanes: 4,
    };
    expect(testSpec(connectionFormFrom(sim.connection), 4, true, sim)).toEqual({
      connection: { kind: 'simulator', halts: true },
      lanes: 4,
      device: 'sim',
      raw: true,
    });
  });
});

describe('pinRows', () => {
  const osrpPin = (number: number, input: boolean, output: boolean) => ({
    number,
    label: `P${number}`,
    input,
    output,
    pull_up: input,
    pull_down: false,
    mode: (input ? 'input' : 'output') as 'input' | 'output',
    pull: (input ? 'up' : 'none') as 'up' | 'none',
  });

  it('offers what each pin of an OSRP device can be, with its level now', () => {
    const rows = pinRows({
      pins: [],
      pin_setup: [
        osrpPin(4, true, false),
        { ...osrpPin(5, true, true), mode: 'off' },
        osrpPin(6, false, true),
      ],
      io: {
        inputs: [false, false, false, true, false],
        outputs: [false, false, false, false, false, true],
      },
    });
    expect(
      rows.map((row) => [row.number, row.modes, row.pulls, row.mode, row.high, row.fixed]),
    ).toEqual([
      [4, ['off', 'input'], ['none', 'up'], 'input', true, false],
      [5, ['off', 'input', 'output'], ['none', 'up'], 'off', null, false],
      [6, ['off', 'output'], [], 'output', true, false],
    ]);
    expect(rows[0].label).toBe('P4');
  });

  it('lists the fixed inputs, then the outputs of a Cockpit-XP controller', () => {
    const io = { inputs: [true, false], outputs: [true] };
    const rows = pinRows({ pins: [], pin_setup: [], io });
    expect(rows.map((row) => [row.key, row.number, row.mode, row.high, row.fixed])).toEqual([
      ['in1', 1, 'input', true, true],
      ['in2', 2, 'input', false, true],
      ['out1', 1, 'output', true, true],
    ]);
    expect(rows.every((row) => row.pulls.length === 0)).toBe(true);
  });

  it('has no rows before the controller reports its levels', () => {
    expect(pinRows({ pins: [], pin_setup: [], io: null })).toEqual([]);
  });

  it('leaves out a number a Cockpit-XP controller has no pin for', () => {
    const pin = (number: number) => ({ number, label: '', input: true, output: false });
    const io = { inputs: [true, true, false], outputs: [] };
    const rows = pinRows({ pins: [pin(1), pin(3)], pin_setup: [], io });
    expect(rows.map((row) => [row.key, row.number, row.high])).toEqual([
      ['in1', 1, true],
      ['in3', 3, false],
    ]);
  });
});

describe('choosing pins', () => {
  const row = (number: number, mode: PinRow['mode'], pulls: PinRow['pulls']): PinRow => ({
    key: `p${number}`,
    number,
    label: null,
    modes: ['off', 'input', 'output'],
    pulls,
    mode,
    pull: mode === 'input' ? 'up' : 'none',
    high: null,
    fixed: false,
  });

  it('pulls a new input up where it can be, else not at all', () => {
    expect(defaultPull(row(1, 'off', ['none', 'up', 'down']))).toBe('up');
    expect(defaultPull(row(1, 'off', ['none', 'down']))).toBe('none');
  });

  it('sends every pin, as changed or as it is', () => {
    const rows = [row(1, 'input', ['none', 'up']), row(2, 'output', [])];
    const draft = { 2: { mode: 'off' as const, pull: 'none' as const } };
    expect(pinChoices(rows, draft)).toEqual([
      { number: 1, mode: 'input', pull: 'up' },
      { number: 2, mode: 'off', pull: 'none' },
    ]);
    expect(pinsChanged(rows, draft)).toBe(true);
    expect(pinsChanged(rows, { 1: { mode: 'input', pull: 'up' } })).toBe(false);
  });

  it('sends nothing of fixed pins', () => {
    expect(pinChoices([{ ...row(1, 'input', []), fixed: true }], {})).toEqual([]);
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

  const connecting = {
    kind: 'connecting',
    controller: 'simulator',
    port: null,
    box_number: null,
  } as const;

  it('starts again when the service started anew', () => {
    const old = [entry(5, { kind: 'lost', detail: null })];
    expect(appendLog(old, [entry(0, connecting)], true)).toEqual([entry(0, connecting)]);
  });

  it('drops entries it already has instead of starting again', () => {
    const old = [entry(4, connecting), entry(5, { kind: 'lost', detail: null })];
    const again = [
      entry(5, { kind: 'lost', detail: null }),
      entry(6, { kind: 'stopped', idle: false }),
    ];
    expect(appendLog(old, again).map((each) => each.seq)).toEqual([4, 5, 6]);
    expect(appendLog(old, [entry(4, connecting)])).toBe(old);
  });
});

describe('startedAnew', () => {
  it('tells by the cursor falling back that the service numbers from scratch', () => {
    expect(startedAnew(40, 3)).toBe(true);
    expect(startedAnew(40, 40)).toBe(false);
    expect(startedAnew(40, 52)).toBe(false);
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

  it('writes what a Control Unit reports', () => {
    const text = (item: Parameters<typeof entry>[1]) => logLine(entry(1, item), t).text;
    expect(text({ kind: 'sector', lane: 1, sector: 2, at_ms: 0 })).toBe('Lane 2: timing point 2');
    expect(text({ kind: 'key', at_ms: 0 })).toBe('Start key pressed');
    expect(text({ kind: 'start_lights', red: 3, at_ms: 0 })).toBe('Start lights: 3 red');
    expect(text({ kind: 'fuel_mode', mode: 'real', pit_lane: false })).toBe(
      'Fuel switch REAL · No pit lane adapter',
    );
    expect(text({ kind: 'fuel', lane: 0, level: 7 })).toBe('Lane 1: fuel 7 of 15');
    expect(text({ kind: 'pit_lane', lane: 0, in_pit: true })).toBe('Lane 1: in the pit lane');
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

  it("names the simulator's chaos buttons by their lane", () => {
    expect(logLine(entry(1, { kind: 'chaos', lane: 1, at_ms: 0 }), t).text).toBe(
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
    const connecting = { kind: 'connecting', controller: 'cockpitxp_usb_box', port: null } as const;
    expect(logLine(entry(0, { ...connecting, box_number: 2 }), t).text).toBe(
      'Connecting to Cockpit-XP USB-Box 2 …',
    );
    expect(logLine(entry(0, { ...connecting, box_number: null }), t).text).toBe(
      'Connecting to the Cockpit-XP USB-Box …',
    );
    expect(
      logLine(entry(1, { kind: 'connected', inputs: 8, outputs: 8, box_number: 3 }), t).text,
    ).toBe('Connected to Cockpit-XP USB-Box 3: 8 inputs, 8 outputs.');
  });
});

describe("logLine for the Raspberry Pi's pins", () => {
  it('names them instead of a port', () => {
    const entry = {
      kind: 'connecting',
      seq: 0,
      since_start_ms: 0,
      controller: 'rpi_gpio',
      port: null,
      box_number: null,
    } as const;
    expect(logLine(entry, t).text).toContain('Raspberry Pi GPIO');
  });
});

describe('logText', () => {
  it('writes one line per entry for the download', () => {
    const text = logText(
      [
        entry(0, {
          kind: 'connecting',
          controller: 'cockpitxp_arduino_due',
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

describe('what a Bepfe-Impulselektronik says besides', () => {
  it('reads as text in the log', () => {
    const text = (item: Partial<ConnectorLogEntry> & { kind: string }) => {
      const line = logLine(entry(1, item), t);
      return [line.tone, line.text];
    };
    expect(text({ kind: 'unknown_message', text: 'HELLO\\x1b' })).toEqual([
      'alert',
      'Unknown message: HELLO\\x1b',
    ]);
    expect(text({ kind: 'refused', sent: 'abc' })).toEqual([
      'alert',
      'The controller refused a command; sent last: abc',
    ]);
    expect(text({ kind: 'messages_dropped' })[0]).toBe('info');
    expect(text({ kind: 'box_chaos', from: 0, to: 1 })).toEqual([
      'event',
      'Chaos button of the controller: 0 → 1 (SlotPilot does not act on it)',
    ]);
    expect(text({ kind: 'bridge', on: true })).toEqual([
      'alert',
      'The bridge switch is on: the relays cannot switch the track power off.',
    ]);
    expect(text({ kind: 'bridge', on: false })).toEqual(['info', 'The bridge switch is off.']);
  });
});
