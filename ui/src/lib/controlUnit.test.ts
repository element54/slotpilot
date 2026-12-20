import { describe, expect, it } from 'vitest';
import { controlUnitLights, controlUnitNotices, controlUnitText } from './controlUnit';
import { translate } from './i18n';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

describe('the Control Unit', () => {
  it('says what its start lights show', () => {
    expect(controlUnitLights(0, t)).toBe('Cars drive');
    expect(controlUnitLights(1, t)).toBe('All cars stopped');
    expect(controlUnitLights(4, t)).toBe('Counting down: 3 red');
    expect(controlUnitLights(7, t)).toBe('Lights out');
    expect(controlUnitLights(9, t)).toBe('False start');
  });

  it('sums its state up in a line', () => {
    expect(
      controlUnitText({ firmware: '5337', lights: 0, fuel_mode: 'real', pit_lane: true }, t),
    ).toBe('Firmware 5337 · Cars drive · Fuel switch REAL · Pit lane adapter');
  });

  it('tells race control which fuel applies and warns of a switch changed', () => {
    expect(controlUnitNotices(null, t)).toEqual([]);
    expect(controlUnitNotices({ fuel: 'race_profile', pit_lane: true, changed: false }, t)).toEqual(
      [{ text: expect.stringContaining('race profile'), warning: false }],
    );
    const notices = controlUnitNotices({ fuel: 'control_unit', pit_lane: false, changed: true }, t);
    expect(notices.map((notice) => notice.warning)).toEqual([false, true, true]);
  });
});
