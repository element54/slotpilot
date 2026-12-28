import { describe, expect, it, vi } from 'vitest';
import { ApiError, type DevicePins, type KnownPins } from './api';
import { translate, type MessageKey, type Params } from './i18n';
import { newDeviceForm, type DeviceForm } from './profiles';
import { PinReader, canReadPins, pinsReadText, readPinsButton } from './readPins.svelte';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const due = (port = 'COM3'): DeviceForm => ({
  ...newDeviceForm('due', 'Due', 'cockpitxp_arduino_due'),
  port,
});

const pin = (number: number, input: boolean, output: boolean) => ({
  number,
  label: '',
  input,
  output,
});

const answer = (seen = 100, pins = [pin(1, true, false)]): DevicePins => ({
  device_id: 'cockpitxp-due:COM3',
  firmware: '1.5',
  pins,
  seen_at_s: seen,
});

const known = (seen: number): KnownPins => ({
  device_id: 'cockpitxp-due:COM3',
  pins: [pin(7, true, true)],
  seen_at_s: seen,
});

/** A reader over a service that answers as `readPins` says. */
function reader(readPins: () => Promise<DevicePins>, loginchange = () => {}) {
  const asked = vi.fn(readPins);
  return { asked, pins: new PinReader({ readPins: asked }, t, loginchange) };
}

describe('the button that reads a device’s pins', () => {
  it('is there for the kinds the service names, whatever they are', () => {
    expect(canReadPins(due(), ['cockpitxp_arduino_due'])).toBe(true);
    expect(canReadPins(due(), ['osrp_tcp'])).toBe(false);
    expect(canReadPins(newDeviceForm('b', 'B', 'bepfe'), ['bepfe'])).toBe(true);
    expect(canReadPins(due(), [])).toBe(false);
  });

  it('is named after what it does and the device', () => {
    expect(readPinsButton(due(), null, t)).toEqual({
      label: 'Read pins: Due',
      disabled: false,
      busy: false,
    });
  });

  it('says what is missing while the connection’s fields name no device', () => {
    const button = readPinsButton(due(' '), null, t);
    expect(button.disabled).toBe(true);
    expect(button.label).toContain('Due: the device needs a port.');
    const osrp = newDeviceForm('esp', 'ESP', 'osrp_ble');
    expect(readPinsButton(osrp, null, t).label).toContain('the uid is 2 to 16 hex digits');
    const box = newDeviceForm('box', 'Box', 'cockpitxp_usb_box');
    expect(readPinsButton(box, null, t).disabled).toBe(false);
  });

  it('is busy for the device being read, and waits for it at the others', () => {
    const reading = { id: 'due', name: 'Due' };
    const own = readPinsButton(due(), reading, t);
    expect(own).toMatchObject({ disabled: true, busy: true });
    const other = readPinsButton({ ...due('COM4'), id: 'other' }, reading, t);
    expect(other).toMatchObject({ disabled: true, busy: false });
    expect(other.label).toContain('Due');
  });
});

describe('what a device said', () => {
  it('is told in short, without outputs too', () => {
    const inputs = Array.from({ length: 47 }, (_, i) => pin(i + 1, true, false));
    expect(pinsReadText(due(), answer(1, inputs), t)).toBe(
      'Due: 47 inputs, no outputs, firmware 1.5',
    );
  });

  it('counts one of each, and leaves out a firmware not told', () => {
    const one = { ...answer(1, [pin(1, true, true)]), firmware: null };
    expect(pinsReadText(due(), one, t)).toBe('Due: 1 input, 1 output');
  });

  it('says how many pins of an OSRP device can be either', () => {
    const esp = newDeviceForm('esp', 'ESP', 'osrp_serial');
    const pins = [pin(1, true, true), pin(2, true, true), pin(3, true, false)];
    expect(pinsReadText(esp, answer(1, pins), t)).toBe(
      'ESP: 3 inputs, 2 outputs (2 pins can be either), firmware 1.5',
    );
  });
});

describe('reading the pins', () => {
  it('asks for the connection in the form and keeps the answer for the device', async () => {
    const { asked, pins } = reader(async () => answer());
    const reading = pins.read(due());
    expect(pins.reading).toEqual({ id: 'due', name: 'Due' });
    await reading;
    expect(asked).toHaveBeenCalledWith({ kind: 'cockpitxp_arduino_due', port: 'COM3' });
    expect(pins.reading).toBeNull();
    expect(pins.notice).toEqual({ ok: true, text: 'Due: 1 input, no outputs, firmware 1.5' });
    expect(pins.over([due()], {}, {})).toEqual({ due: answer() });
  });

  it('asks one device at a time', async () => {
    let done = (_: DevicePins) => {};
    const { asked, pins } = reader(() => new Promise((resolve) => (done = resolve)));
    const first = pins.read(due());
    await pins.read({ ...due('COM4'), id: 'other' });
    expect(asked).toHaveBeenCalledTimes(1);
    done(answer());
    await first;
  });

  it('drops the answer once the connection changes, for good', async () => {
    const { pins } = reader(async () => answer());
    await pins.read(due());
    expect(pins.over([due('COM4')], { due: known(1) }, {})).toEqual({ due: known(1) });
    pins.follow([{ ...due(), name: 'Renamed' }]);
    expect(pins.over([due()], {}, {})).toEqual({ due: answer() });
    pins.follow([due('COM4')]);
    expect(pins.over([due()], {}, {})).toEqual({});
  });

  it('takes no answer for a connection changed meanwhile', async () => {
    let done = (_: DevicePins) => {};
    const { pins } = reader(() => new Promise((resolve) => (done = resolve)));
    const reading = pins.read(due());
    pins.follow([due('COM4')]);
    done(answer());
    await reading;
    expect(pins.notice).toBeNull();
    expect(pins.reading).toBeNull();
    expect(pins.over([due()], {}, {})).toEqual({});
  });

  it('gives way to newer pins of the same device, not to those of the saved track', async () => {
    const { pins } = reader(async () => answer(100));
    await pins.read(due());
    const byDevice = { due: { device: 'cockpitxp-due:COM3' } };
    expect(pins.over([due()], { due: known(200) }, byDevice)).toEqual({ due: known(200) });
    expect(pins.over([due()], { due: known(50) }, byDevice)).toEqual({ due: answer(100) });
    const byTrack = { due: { track: 'home' } };
    expect(pins.over([due()], { due: known(200) }, byTrack)).toEqual({ due: answer(100) });
  });

  it('says why a device did not tell, and keeps what it said before', async () => {
    const answers = [
      async () => answer(),
      async () => {
        throw new ApiError('device_not_read', undefined, { reason: 'no_answer' });
      },
    ];
    const { pins } = reader(() => answers.shift()!());
    await pins.read(due());
    await pins.read(due());
    expect(pins.notice?.ok).toBe(false);
    expect(pins.notice?.text).toContain('Due');
    expect(pins.notice?.text).toContain(t('controller.error.no_answer'));
    expect(pins.over([due()], {}, {})).toEqual({ due: answer() });
  });

  it('names a refusal in its own words, also for a cause this UI does not know', async () => {
    const loginchange = vi.fn();
    const errors = [
      new ApiError('not_in_setup'),
      new ApiError('device_not_read', undefined, { reason: 'brand_new' }),
      new ApiError('unauthorized'),
    ];
    const { pins } = reader(async () => {
      throw errors.shift();
    }, loginchange);
    await pins.read(due());
    expect(pins.notice?.text).toContain(t('api_error.not_in_setup'));
    await pins.read(due());
    expect(pins.notice?.text).toContain(t('api_error.device_not_read'));
    expect(loginchange).not.toHaveBeenCalled();
    await pins.read(due());
    expect(loginchange).toHaveBeenCalledOnce();
  });

  it('forgets everything with the form', async () => {
    const { pins } = reader(async () => answer());
    await pins.read(due());
    pins.clear();
    expect(pins.notice).toBeNull();
    expect(pins.over([due()], {}, {})).toEqual({});
  });
});
