import { describe, expect, it } from 'vitest';
import {
  devicePinFieldText,
  devicePinFromText,
  devicePinOptions,
  devicePinText,
  matchingDevicePins,
  matchingPins,
  pinFromText,
  pinOptionText,
  pinOptions,
  type PinOption,
} from './pinChoice';
import { newDeviceForm, newTrackForm } from './profiles';
import type { PinName } from './wiring';

const pins: PinName[] = [
  { number: 12, label: 'RO1', input: false, output: true },
  { number: 4, label: 'DI1', input: true, output: false },
  { number: 5, label: 'DI2', input: true, output: false },
  { number: 40, label: 'GPIO40', input: true, output: true },
];

describe('pinOptions', () => {
  it("offers the Raspberry Pi's pins, seen or not", () => {
    const own = pinOptions('rpi_gpio', [], 'output') ?? [];
    expect(own).toHaveLength(26);
    expect(own[0]).toEqual({ number: 2, label: 'GPIO2' });
    expect(pinOptions('rpi_gpio', pins, 'input')).toEqual(own);
    expect(pinFromText('gpio17', own)).toBe(17);
  });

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
    const box = pinOptions('cockpitxp_usb_box', [], 'output');
    expect(box).toHaveLength(16);
    expect(box?.[0]).toEqual({ number: 1, label: null });
    expect(box?.[15]).toEqual({ number: 16, label: null });
    expect(pinOptions('cockpitxp_arduino_due', [], 'input')).toHaveLength(64);
    expect(pinOptions('cockpitxp_arduino_due', [], 'output')).toHaveLength(16);
  });

  it('lists exactly the numbers a Cockpit-XP controller had when last connected', () => {
    // A USB box with 12 inputs and 4 outputs.
    const box: PinName[] = Array.from({ length: 12 }, (_, index) => ({
      number: index + 1,
      label: '',
      input: true,
      output: index < 4,
    }));
    const inputs = pinOptions('cockpitxp_usb_box', box, 'input');
    expect(inputs).toHaveLength(12);
    expect(inputs?.[11]).toEqual({ number: 12, label: null });
    expect(pinOptions('cockpitxp_usb_box', box, 'output')).toEqual([
      { number: 1, label: null },
      { number: 2, label: null },
      { number: 3, label: null },
      { number: 4, label: null },
    ]);
    // The Due with 47 inputs has no outputs at all.
    const due: PinName[] = Array.from({ length: 48 }, (_, index) => ({
      number: index + 1,
      label: `D${index + 100}`,
      input: true,
      output: false,
    })).filter((pin) => pin.number !== 27);
    const offered = pinOptions('cockpitxp_arduino_due', due, 'input') ?? [];
    expect(offered).toHaveLength(47);
    expect(offered.slice(25, 27).map((option) => option.number)).toEqual([26, 28]);
    expect(offered.at(-1)).toEqual({ number: 48, label: 'D147' });
    expect(pinOptions('cockpitxp_arduino_due', due, 'output')).toBeNull();
  });

  it('names a Cockpit-XP Arduino Due’s pins by direction', () => {
    const due: PinName[] = [
      { number: 3, label: 'D8', output_label: 'D27', input: true, output: true },
      { number: 26, label: 'D17', input: true, output: false },
    ];
    expect(pinOptions('cockpitxp_arduino_due', due, 'input')).toEqual([
      { number: 3, label: 'D8' },
      { number: 26, label: 'D17' },
    ]);
    expect(pinOptions('cockpitxp_arduino_due', due, 'output')).toEqual([
      { number: 3, label: 'D27' },
    ]);
  });

  it('names inputs 1 to 25 of a Cockpit-XP Arduino Due that told no names yet', () => {
    const older: PinName[] = [
      { number: 25, label: '', input: true, output: false },
      { number: 26, label: '', input: true, output: false },
    ];
    expect(pinOptions('cockpitxp_arduino_due', older, 'input')).toEqual([
      { number: 25, label: 'D44' },
      { number: 26, label: null },
    ]);
    const unseen = pinOptions('cockpitxp_arduino_due', [], 'input') ?? [];
    expect(unseen).toHaveLength(64);
    expect(unseen.filter((option) => option.label !== null)).toHaveLength(25);
    expect(unseen[2]).toEqual({ number: 3, label: 'D8' });
    const outputs = pinOptions('cockpitxp_arduino_due', [], 'output') ?? [];
    expect(outputs.every((option) => option.label === null)).toBe(true);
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
    const box = pinOptions('cockpitxp_usb_box', [], 'input') ?? [];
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

  it('takes a pin as the list shows it', () => {
    for (const option of inputs ?? []) {
      expect(pinFromText(pinOptionText(option), inputs)).toBe(option.number);
    }
    expect(pinFromText('4·di1', inputs)).toBe(4);
    expect(pinFromText('4 · DI2', inputs)).toBeNaN();
  });

  it('takes a plain number of a Cockpit-XP Arduino Due as its own, not the Arduino’s', () => {
    const due = pinOptions('cockpitxp_arduino_due', [], 'input');
    expect(pinFromText('3', due)).toBe(3);
    expect(pinFromText('D3', due)).toBe(1);
    expect(pinFromText('d8', due)).toBe(3);
  });

  it('is NaN for text that names no pin', () => {
    expect(pinFromText('RO1', inputs)).toBeNaN();
    expect(pinFromText('DI', inputs)).toBeNaN();
    expect(pinFromText('1.5', inputs)).toBeNaN();
    expect(pinFromText('-3', inputs)).toBeNaN();
    expect(pinFromText('DI1', null)).toBeNaN();
  });
});

describe('pins of every device', () => {
  const form = newTrackForm();
  form.devices.push(newDeviceForm('esp', 'ESP32 Kurve', 'osrp_tcp'));
  form.devices.push(newDeviceForm('box', 'Box', 'cockpitxp_usb_box'));
  const seen = { esp: { pins, seen: '' } };

  it('are offered device by device as "device · pin", by name where known', () => {
    const options = devicePinOptions(form, seen, 'input');
    // The simulator offers no list; the box its numbers 1 to 16.
    expect(options.slice(0, 4).map((option) => option.text)).toEqual([
      'ESP32 Kurve · DI1',
      'ESP32 Kurve · DI2',
      'ESP32 Kurve · GPIO40',
      'Box · 1',
    ]);
    expect(options).toHaveLength(3 + 16);
    expect(options[0]).toEqual({
      number: 4,
      label: 'DI1',
      device: 'esp',
      deviceName: 'ESP32 Kurve',
      text: 'ESP32 Kurve · DI1',
    });
    expect(devicePinText('Due', { number: 7, label: null })).toBe('Due · 7');
  });

  it('leave out a Bepfe-Impulselektronik where a button or refuel sensor goes', () => {
    const box = { devices: [newDeviceForm('box', 'Box', 'bepfe'), ...form.devices.slice(1, 2)] };
    const devices = (levels: boolean) => [
      ...new Set(devicePinOptions(box, seen, 'input', levels).map((option) => option.device)),
    ];
    expect(devicePinOptions(box, seen, 'output').filter((o) => o.device === 'box')).toHaveLength(8);
    expect(devices(false)).toEqual(['box', 'esp']);
    expect(devices(true)).toEqual(['esp']);
  });

  it('narrow by any part of the text or the number', () => {
    const options = devicePinOptions(form, seen, 'input');
    expect(matchingDevicePins(options, 'kurve di').map((o) => o.number)).toEqual([4, 5]);
    expect(matchingDevicePins(options, '4').map((o) => [o.device, o.number])).toEqual([
      ['esp', 4],
      ['esp', 40],
      ['box', 4],
      ['box', 14],
    ]);
    expect(matchingDevicePins(options, ' ')).toBe(options);
  });

  it('read a typed text as a pin of the device it names, else of the field’s device', () => {
    const options = devicePinOptions(form, seen, 'input');
    expect(devicePinFromText('', form, options, 'esp')).toBeNull();
    expect(devicePinFromText('esp32 kurve · di2', form, options, 'box')).toEqual({
      device: 'esp',
      number: 5,
    });
    expect(devicePinFromText('Box · 12', form, options, 'esp')).toEqual({
      device: 'box',
      number: 12,
    });
    expect(devicePinFromText('box·3', form, options, 'esp')).toEqual({ device: 'box', number: 3 });
    expect(devicePinFromText('DI1', form, options, 'esp')).toEqual({ device: 'esp', number: 4 });
    expect(devicePinFromText('7', form, options, 'simulator')).toEqual({
      device: 'simulator',
      number: 7,
    });
    expect(devicePinFromText('Nowhere · 1', form, options, 'esp')).toEqual({
      device: 'esp',
      number: NaN,
    });
    expect(devicePinFromText('Box · DI1', form, options, 'esp')).toEqual({
      device: 'box',
      number: NaN,
    });
    expect(devicePinFromText('Box ·', form, options, 'esp')).toEqual({
      device: 'box',
      number: NaN,
    });
  });

  it('show a field’s pin as the list does, with the device’s name', () => {
    const options = devicePinOptions(form, seen, 'input');
    const text = (device: string, number: number | null) =>
      devicePinFieldText(form, options, { device, number });
    expect(text('esp', 5)).toBe('ESP32 Kurve · DI2');
    expect(text('box', 3)).toBe('Box · 3');
    // Pins the list does not offer still show by number.
    expect(text('simulator', 7)).toBe('Simulator · 7');
    expect(text('esp', 99)).toBe('ESP32 Kurve · 99');
    // A device the form lacks shows by its id.
    expect(text('gone', 2)).toBe('gone · 2');
    expect(text('esp', null)).toBe('');
    expect(text('esp', NaN)).toBe('');
  });

  it('read back from the text they show', () => {
    const options = devicePinOptions(form, seen, 'input');
    for (const pin of [
      { device: 'esp', number: 40 },
      { device: 'box', number: 16 },
      { device: 'simulator', number: 2 },
    ]) {
      const shown = devicePinFieldText(form, options, pin);
      expect(devicePinFromText(shown, form, options, 'esp')).toEqual(pin);
    }
  });
});

describe('pins of a Cockpit-XP Arduino Due among several devices', () => {
  const form = newTrackForm();
  form.devices.push(newDeviceForm('due', 'Due', 'cockpitxp_arduino_due'));
  form.devices.push(newDeviceForm('esp', 'ESP', 'osrp_tcp'));
  const due: PinName[] = [
    { number: 1, label: 'D3', output_label: 'D25', input: true, output: true },
    { number: 3, label: 'D8', output_label: 'D27', input: true, output: true },
  ];
  const seen = { due: { pins: due, seen: '' }, esp: { pins, seen: '' } };
  const options = devicePinOptions(form, seen, 'input');

  it('are listed with number and name, and shown in the field by name', () => {
    expect(options.slice(0, 3).map((option) => option.text)).toEqual([
      'Due · 1 · D3',
      'Due · 3 · D8',
      'ESP · DI1',
    ]);
    expect(devicePinFieldText(form, options, { device: 'due', number: 3 })).toBe('Due · D8');
    const outputs = devicePinOptions(form, seen, 'output');
    expect(devicePinFieldText(form, outputs, { device: 'due', number: 3 })).toBe('Due · D27');
  });

  it('are found by number, name and every text shown', () => {
    for (const text of ['3', 'D8', 'd8', '3 · D8', 'Due · 3', 'Due · D8', 'due·3·d8']) {
      expect(devicePinFromText(text, form, options, 'due'), text).toEqual({
        device: 'due',
        number: 3,
      });
      expect(
        matchingDevicePins(options, text).map((option) => option.number),
        text,
      ).toContain(3);
    }
    for (const option of options) {
      expect(devicePinFromText(option.text, form, options, 'due')).toEqual({
        device: option.device,
        number: option.number,
      });
    }
    expect(devicePinFromText('D3', form, options, 'due')?.number).toBe(1);
    expect(devicePinFromText('Due · 3 · D3', form, options, 'due')?.number).toBeNaN();
  });

  it('that has no name yet are listed and shown by number', () => {
    const unseen = devicePinOptions(form, {}, 'input');
    expect(unseen[2].text).toBe('Due · 3 · D8');
    expect(unseen[25].text).toBe('Due · 26');
    expect(devicePinFieldText(form, unseen, { device: 'due', number: 26 })).toBe('Due · 26');
  });
});
