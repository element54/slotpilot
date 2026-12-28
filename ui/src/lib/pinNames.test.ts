import { describe, expect, it } from 'vitest';
import { knownPinLabel, pinLabel } from './pinNames';
import type { PinName } from './wiring';

const due: PinName[] = [
  { number: 3, label: 'D8', output_label: 'D27', input: true, output: true },
  { number: 26, label: 'D17', input: true, output: false },
];

describe('pinLabel', () => {
  it('names input and output of one number apart', () => {
    expect(pinLabel(due, 3, 'input')).toBe('D8');
    expect(pinLabel(due, 3, 'output')).toBe('D27');
  });

  it('gives no output the name of an input', () => {
    expect(pinLabel(due, 26, 'input')).toBe('D17');
    expect(pinLabel(due, 26, 'output')).toBeNull();
  });

  it('names both directions of one pin alike', () => {
    const pins = [{ number: 40, label: 'GPIO40', input: true, output: true }];
    expect(pinLabel(pins, 40, 'input')).toBe('GPIO40');
    expect(pinLabel(pins, 40, 'output')).toBe('GPIO40');
  });
});

describe('knownPinLabel', () => {
  const kind = 'cockpitxp_arduino_due';

  it('names the inputs every Due shares before it was ever connected', () => {
    expect(knownPinLabel(kind, [], 1, 'input')).toBe('D3');
    expect(knownPinLabel(kind, [], 25, 'input')).toBe('D44');
    expect(knownPinLabel(kind, [], 26, 'input')).toBeNull();
    expect(knownPinLabel(kind, [], 0, 'input')).toBeNull();
    expect(knownPinLabel(kind, [], 3, 'output')).toBeNull();
  });

  it('does so for a Due an older version remembers without names', () => {
    const older = due.map(({ number, input, output }) => ({ number, label: '', input, output }));
    expect(knownPinLabel(kind, older, 3, 'input')).toBe('D8');
    expect(knownPinLabel(kind, older, 3, 'output')).toBeNull();
    expect(knownPinLabel(kind, older, 26, 'input')).toBeNull();
  });

  it('takes the names the device gave', () => {
    expect(knownPinLabel(kind, due, 3, 'output')).toBe('D27');
    expect(knownPinLabel(kind, due, 26, 'input')).toBe('D17');
    expect(knownPinLabel(kind, due, 26, 'output')).toBeNull();
  });

  it('knows no names of a Cockpit-XP USB-Box', () => {
    expect(knownPinLabel('cockpitxp_usb_box', [], 3, 'input')).toBeNull();
  });
});
