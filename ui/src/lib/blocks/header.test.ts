import { describe, expect, it } from 'vitest';
import { footerParts, footerSettings } from './footer';
import { headerParts, headerSettings } from './header';

describe('the head and the foot of the TV big screen as blocks', () => {
  it('shows every part of the head by default, as the TV big screen does', () => {
    expect(headerParts({})).toEqual({
      logos: true,
      session: true,
      weather: true,
      state: true,
      clock: true,
    });
    expect(headerSettings.map((field) => [field.key, field.type])).toEqual([
      ['logos', 'switch'],
      ['session', 'switch'],
      ['weather', 'switch'],
      ['state', 'switch'],
      ['clock', 'switch'],
    ]);
  });

  it('leaves out each part of the head switched off', () => {
    expect(headerParts({ weather: false, clock: false })).toEqual({
      logos: true,
      session: true,
      weather: false,
      state: true,
      clock: false,
    });
  });

  it('shows every part of the foot by default, and leaves out those switched off', () => {
    expect(footerParts({})).toEqual({ fastest: true, event: true, track: true });
    expect(footerParts({ event: false })).toEqual({ fastest: true, event: false, track: true });
    expect(footerSettings.map((field) => field.key)).toEqual(['fastest', 'event', 'track']);
  });
});
