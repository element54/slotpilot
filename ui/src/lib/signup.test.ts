import { describe, expect, it } from 'vitest';
import { ApiError } from './api';
import { parseRoute } from './views/route';
import {
  afterStatusFailure,
  draftProblems,
  emptyDraft,
  keep,
  phoneViewLink,
  readKept,
  signupInput,
  signupLink,
  stillWaiting,
  wifiQrUrl,
} from './signup';

describe('the guests’ sign-up form', () => {
  it('needs a first name and a car of some kind', () => {
    expect(draftProblems(emptyDraft())).toEqual(['first_name', 'new_car']);
    expect(draftProblems({ ...emptyDraft(), firstName: 'Anna', model: 'GT3' })).toEqual([]);
    expect(draftProblems({ ...emptyDraft(), firstName: 'Anna', car: 'saved' })).toEqual([
      'saved_car',
    ]);
    expect(draftProblems({ ...emptyDraft(), firstName: 'Anna', car: 'none' })).toEqual([]);
  });

  it('keeps texts within what the service takes', () => {
    const long = 'x'.repeat(41);
    expect(draftProblems({ ...emptyDraft(), firstName: long, car: 'none' })).toEqual(['too_long']);
    expect(
      draftProblems({ ...emptyDraft(), firstName: 'A', spokenName: 'y'.repeat(60), car: 'none' }),
    ).toEqual([]);
    // Spaces the service drops do not count.
    expect(
      draftProblems({ ...emptyDraft(), firstName: ` ${'x'.repeat(40)}  `, car: 'none' }),
    ).toEqual([]);
  });

  it('sends tidy texts, empty ones as none, and the car chosen', () => {
    expect(
      signupInput({
        ...emptyDraft(),
        firstName: '  Anna  Lena ',
        lastName: ' ',
        maker: ' Maker ',
      }),
    ).toEqual({
      first_name: 'Anna Lena',
      last_name: null,
      spoken_name: null,
      car: { kind: 'new', maker: 'Maker', model: null },
    });
    expect(
      signupInput({ ...emptyDraft(), firstName: 'A', car: 'saved', savedCar: '7' }).car,
    ).toEqual({ kind: 'saved', id: 7 });
    expect(signupInput({ ...emptyDraft(), firstName: 'A', car: 'none' }).car).toEqual({
      kind: 'none',
    });
  });
});

describe('the sign-ups a phone keeps', () => {
  it('reads only what it wrote', () => {
    expect(readKept(null)).toEqual([]);
    expect(readKept('nonsense')).toEqual([]);
    expect(readKept('{"token": "a"}')).toEqual([]);
    expect(readKept('[{"token": "a", "name": "Anna"}, {"token": 1}]')).toEqual([
      { token: 'a', name: 'Anna' },
    ]);
  });

  it('adds the newest last, once', () => {
    const anna = { token: 'a', name: 'Anna' };
    const bo = { token: 'b', name: 'Bo' };
    expect(keep(keep([anna], bo), anna)).toEqual([bo, anna]);
  });

  it('drops a sign-up the service forgot, and only that one', () => {
    const anna = { token: 'a', name: 'Anna' };
    const bo = { token: 'b', name: 'Bo' };
    expect(afterStatusFailure([anna, bo], 'a', new ApiError('unknown_signup'))).toEqual([bo]);
  });

  it('keeps a sign-up when asking after it failed otherwise', () => {
    const anna = { token: 'a', name: 'Anna' };
    expect(afterStatusFailure([anna], 'a', new ApiError('network'))).toEqual([anna]);
    expect(afterStatusFailure([anna], 'a', new TypeError('Failed to fetch'))).toEqual([anna]);
  });

  it('asks again while one waits', () => {
    expect(stillWaiting(['accepted', 'pending'])).toBe(true);
    expect(stillWaiting(['accepted', 'rejected'])).toBe(false);
  });
});

describe('the sign-up’s addresses', () => {
  it('puts the key into the link and the Wi-Fi’s QR code', () => {
    expect(signupLink('http://192.168.1.20:8080/', 'a b')).toBe(
      'http://192.168.1.20:8080/signup?key=a%20b',
    );
    expect(wifiQrUrl('k')).toBe('/api/signup/wifi-qr?key=k');
  });

  it('opens the phone view by its id once a sign-up is accepted', () => {
    expect(phoneViewLink()).toBe('/view/slotpilot-phone');
    expect(parseRoute(phoneViewLink(), '')).toMatchObject({
      page: 'view',
      settings: { design: 'slotpilot-phone', lanes: null },
    });
  });
});
