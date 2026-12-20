import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Status } from '../protocol';
import type { DisplayAddress, SignupCodes } from '../api';
import {
  followSignup,
  readSignup,
  SAMPLE_SIGNUP,
  SIGNUP_RETRY_MS,
  signupReadKey,
  signupShown,
  signupWanted,
  type SignupSight,
} from './signupQr';

const status = (open: boolean, revision = 1) =>
  ({ signups: { open, pending: 0, revision } }) as Status;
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

  it('reads again whenever the codes of the opening change, as a new key', () => {
    expect(signupReadKey(status(true, 7), false)).toBe('7');
    expect(signupReadKey(status(true, 8), false)).toBe('8');
    expect(signupReadKey(null, false)).toBe('');
    expect(signupReadKey(status(false, 7), false)).toBeNull();
    expect(signupReadKey(status(true, 7), true)).toBeNull();
  });
});

describe('following the sign-up of the block signup-qr', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  const sight: SignupSight = { signup: opening, origin: 'http://localhost:8080' };

  it('reads once and shows what it read', async () => {
    const shown: (SignupSight | null)[] = [];
    const load = vi.fn(() => Promise.resolve(sight));
    followSignup(load, (read) => shown.push(read));
    await vi.waitFor(() => expect(shown).toEqual([sight]));
    expect(load).toHaveBeenCalledTimes(1);
  });

  it('shows nothing after a failed read and reads again a while later', async () => {
    vi.useFakeTimers();
    const shown: (SignupSight | null)[] = [];
    let fails = true;
    const load = vi.fn(() =>
      fails ? Promise.reject(new Error('offline')) : Promise.resolve(sight),
    );
    followSignup(load, (read) => shown.push(read));
    await vi.advanceTimersByTimeAsync(0);
    expect(shown).toEqual([null]);
    await vi.advanceTimersByTimeAsync(SIGNUP_RETRY_MS - 1);
    expect(load).toHaveBeenCalledTimes(1);
    fails = false;
    await vi.advanceTimersByTimeAsync(1);
    expect(load).toHaveBeenCalledTimes(2);
    expect(shown).toEqual([null, sight]);
    await vi.advanceTimersByTimeAsync(SIGNUP_RETRY_MS * 3);
    expect(load).toHaveBeenCalledTimes(2);
  });

  it('shows nothing and reads no more once stopped', async () => {
    vi.useFakeTimers();
    const shown: (SignupSight | null)[] = [];
    const load = vi.fn(() => Promise.reject(new Error('offline')));
    const stop = followSignup(load, (read) => shown.push(read));
    stop();
    await vi.advanceTimersByTimeAsync(SIGNUP_RETRY_MS * 3);
    expect(shown).toEqual([]);
    expect(load).toHaveBeenCalledTimes(1);
  });
});
