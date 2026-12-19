import { describe, expect, it } from 'vitest';
import type { Status } from '../protocol';
import type { DisplayAddress, SignupCodes } from '../api';
import { readSignup, SAMPLE_SIGNUP, signupShown, signupWanted } from './signupQr';

const status = (open: boolean) => ({ signups: { open, pending: 0 } }) as Status;
const opening = { key: 'k3y', wifi_name: 'Club' };

describe('the block signup-qr', () => {
  it('reads the opening while the sign-up is open, or before the status tells', () => {
    expect(signupWanted(status(true), false)).toBe('read');
    expect(signupWanted(null, false)).toBe('read');
    expect(signupWanted(status(false), false)).toBe('closed');
  });

  it('shows an example in a preview', () => {
    expect(signupWanted(status(false), true)).toBe('sample');
    expect(signupShown('sample', null, {})).toEqual({
      key: SAMPLE_SIGNUP.key,
      wifiName: null,
    });
  });

  it("shows the codes of the opening read, the Wi-Fi's unless switched off", () => {
    expect(signupShown('read', opening, {})).toEqual({ key: 'k3y', wifiName: 'Club' });
    expect(signupShown('read', opening, { wifi: false })).toEqual({ key: 'k3y', wifiName: null });
    expect(signupShown('read', { key: 'k3y', wifi_name: null }, {})).toEqual({
      key: 'k3y',
      wifiName: null,
    });
  });

  it('shows nothing while closed, or when the service gives no opening', () => {
    expect(signupShown('closed', opening, {})).toBeNull();
    expect(signupShown('read', null, {})).toBeNull();
  });

  it('reads the codes of the opening, whatever the slide show, with the address of the links', async () => {
    const page = { origin: 'http://localhost:8080', hostname: 'localhost' };
    const display: DisplayAddress = { address: 'http://192.168.1.2:8080', source: 'automatic' };
    const reads: string[] = [];
    const api = (codes: SignupCodes | null, address: DisplayAddress | null) => ({
      signupCodes: () => {
        reads.push('codes');
        return Promise.resolve(codes);
      },
      displayAddress: () =>
        address === null ? Promise.reject(new Error('none')) : Promise.resolve(address),
    });
    await expect(readSignup(api(opening, display), page)).resolves.toEqual({
      signup: opening,
      origin: 'http://192.168.1.2:8080',
    });
    expect(reads).toEqual(['codes']);
    // Closed: no codes; without the display address, the page's own.
    await expect(readSignup(api(null, null), page)).resolves.toEqual({
      signup: null,
      origin: 'http://localhost:8080',
    });
  });
});
