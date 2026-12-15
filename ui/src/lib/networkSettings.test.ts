import { describe, expect, it } from 'vitest';
import { displayAddressToSave, modeOf } from './networkSettings';

describe('modeOf', () => {
  it('is fixed while an address is fixed', () => {
    const automatic = { address: 'http://192.168.1.20:8080' };
    expect(modeOf({ fixed: null, automatic })).toBe('automatic');
    expect(modeOf({ fixed: 'http://slotpilot.local:8080', automatic })).toBe('fixed');
  });
});

describe('displayAddressToSave', () => {
  it('sends no address for automatic', () => {
    expect(displayAddressToSave('automatic', 'http://slotpilot.local')).toEqual({ fixed: null });
  });

  it('sends the address typed, without outer spaces', () => {
    expect(displayAddressToSave('fixed', ' http://slotpilot.local:8080 ')).toEqual({
      fixed: 'http://slotpilot.local:8080',
    });
  });

  it('has nothing to save while a fixed address is wanted but empty', () => {
    expect(displayAddressToSave('fixed', '  ')).toBeNull();
  });
});
