import { describe, expect, it } from 'vitest';
import { matchingPins, pinFromText, pinOptionText, pinOptions, type PinOption } from './pinChoice';
import type { PinName } from './wiring';

const pins: PinName[] = [
  { number: 12, label: 'RO1', input: false, output: true },
  { number: 4, label: 'DI1', input: true, output: false },
  { number: 5, label: 'DI2', input: true, output: false },
  { number: 40, label: 'GPIO40', input: true, output: true },
];

describe('pinOptions', () => {
  it('lists the pins a device names for the direction, by number', () => {
    expect(pinOptions('osrp_serial', pins, 'input')).toEqual([
      { number: 4, label: 'DI1' },
      { number: 5, label: 'DI2' },
      { number: 40, label: 'GPIO40' },
    ]);
    expect(pinOptions('osrp_tcp', pins, 'output')).toEqual([
      { number: 12, label: 'RO1' },
      { number: 40, label: 'GPIO40' },
    ]);
  });

  it('has no list for a device whose pins are unknown', () => {
    expect(pinOptions('osrp_ble', [], 'input')).toBeNull();
    expect(pinOptions('osrp_serial', [pins[0]], 'input')).toBeNull();
  });

  it('lists the numbers up to the limit for controllers without names', () => {
    const box = pinOptions('legacy_usb_box', [], 'output');
    expect(box).toHaveLength(16);
    expect(box?.[0]).toEqual({ number: 1, label: null });
    expect(box?.[15]).toEqual({ number: 16, label: null });
    expect(pinOptions('legacy_arduino_due', [], 'input')).toHaveLength(64);
    expect(pinOptions('legacy_arduino_due', [], 'output')).toHaveLength(16);
  });

  it('lists exactly the numbers a legacy controller had when last connected', () => {
    // A USB box with 12 inputs and 4 outputs.
    const box: PinName[] = Array.from({ length: 12 }, (_, index) => ({
      number: index + 1,
      label: '',
      input: true,
      output: index < 4,
    }));
    const inputs = pinOptions('legacy_usb_box', box, 'input');
    expect(inputs).toHaveLength(12);
    expect(inputs?.[11]).toEqual({ number: 12, label: null });
    expect(pinOptions('legacy_usb_box', box, 'output')).toEqual([
      { number: 1, label: null },
      { number: 2, label: null },
      { number: 3, label: null },
      { number: 4, label: null },
    ]);
    // The Due with 47 inputs has no outputs at all.
    const due: PinName[] = Array.from({ length: 47 }, (_, index) => ({
      number: index + 1,
      label: '',
      input: true,
      output: false,
    }));
    expect(pinOptions('legacy_arduino_due', due, 'input')).toHaveLength(47);
    expect(pinOptions('legacy_arduino_due', due, 'output')).toBeNull();
  });

  it('has no list for the simulator', () => {
    expect(pinOptions('simulator', pins, 'input')).toBeNull();
  });
});

describe('pinOptionText', () => {
  it('shows the number with the name, if any', () => {
    expect(pinOptionText({ number: 4, label: 'DI1' })).toBe('4 · DI1');
    expect(pinOptionText({ number: 7, label: null })).toBe('7');
  });
});

describe('matchingPins', () => {
  const options: PinOption[] = pinOptions('osrp_serial', pins, 'input') ?? [];

  it('keeps them all while nothing is typed', () => {
    expect(matchingPins(options, '  ')).toEqual(options);
  });

  it('narrows by the start of the number', () => {
    expect(matchingPins(options, '4').map((o) => o.number)).toEqual([4, 40]);
    expect(matchingPins(options, '40').map((o) => o.number)).toEqual([40]);
  });

  it('narrows by a part of the name, in any case', () => {
    expect(matchingPins(options, 'di').map((o) => o.number)).toEqual([4, 5]);
    expect(matchingPins(options, ' Gpio ').map((o) => o.number)).toEqual([40]);
    expect(matchingPins(options, '2').map((o) => o.number)).toEqual([5]);
    expect(matchingPins(options, 'x')).toEqual([]);
  });

  it('narrows numbers without names by their start', () => {
    const box = pinOptions('legacy_usb_box', [], 'input') ?? [];
    expect(matchingPins(box, '1').map((o) => o.number)).toEqual([1, 10, 11, 12, 13, 14, 15, 16]);
  });
});

describe('pinFromText', () => {
  const inputs = pinOptions('osrp_serial', pins, 'input');

  it('is empty for nothing typed', () => {
    expect(pinFromText('', inputs)).toBeNull();
    expect(pinFromText('   ', inputs)).toBeNull();
  });

  it('takes a whole number as it is, also one not listed', () => {
    expect(pinFromText('4', inputs)).toBe(4);
    expect(pinFromText(' 007 ', inputs)).toBe(7);
    expect(pinFromText('200', null)).toBe(200);
  });

  it('resolves a name of the direction, in any case', () => {
    expect(pinFromText('di2', inputs)).toBe(5);
    expect(pinFromText(' GPIO40 ', inputs)).toBe(40);
  });

  it('is NaN for text that names no pin', () => {
    expect(pinFromText('RO1', inputs)).toBeNaN();
    expect(pinFromText('DI', inputs)).toBeNaN();
    expect(pinFromText('1.5', inputs)).toBeNaN();
    expect(pinFromText('-3', inputs)).toBeNaN();
    expect(pinFromText('DI1', null)).toBeNaN();
  });
});
