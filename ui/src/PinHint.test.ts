import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import PinHint from './PinHint.svelte';
import { translate, type MessageKey, type Params } from './lib/i18n';
import { newDeviceForm } from './lib/profiles';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);
const device = newDeviceForm('relays', 'Relays', 'osrp_serial');
const pins = [{ number: 4, label: 'DI1', input: true, output: false }];

const text = (number: number | null, known: typeof pins, shown = device) =>
  render(PinHint, { props: { t, device: shown, pins: known, number, use: 'input' } })
    .body.replace(/<[^>]*>/g, '')
    .trim();

describe('the hint at a pin field', () => {
  it('says what to do when a name is typed and the pins of the device are unknown', () => {
    const hint = text(NaN, []);
    expect(hint).toContain('Test connector');
    expect(hint).toContain('number');
  });

  it('names the pin, or says the device lacks it, once its pins are known', () => {
    expect(text(4, pins)).toBe('DI1');
    expect(text(7, pins)).toBe('not on the device');
    expect(text(NaN, pins)).toBe('not on the device');
  });

  it('says nothing about a number while the pins are unknown, nor of an empty field', () => {
    expect(text(4, [])).toBe('');
    expect(text(null, [])).toBe('');
  });

  it('refuses a name for a device whose pins have none', () => {
    expect(text(NaN, [], newDeviceForm('due', 'Due', 'cockpitxp_arduino_due'))).toBe(
      'not on the device',
    );
  });
});
