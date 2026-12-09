import { describe, expect, it } from 'vitest';
import { translate } from './i18n';
import { pitBadge, pitOpenHint } from './pits';

const t = (key: Parameters<typeof translate>[1], params?: Parameters<typeof translate>[2]) =>
  translate('en', key, params);

describe('pitBadge', () => {
  it('tells the stops made and those still required', () => {
    expect(pitBadge({ pit_stops: 0, pit_stops_open: null }, t)).toBeNull();
    expect(pitBadge({ pit_stops: 2, pit_stops_open: null }, t)).toBe('2× pit');
    expect(pitBadge({ pit_stops: 0, pit_stops_open: 2 }, t)).toBe('0× pit, 2 required open');
    expect(pitBadge({ pit_stops: 2, pit_stops_open: 0 }, t)).toBe('2× pit ✓');
  });
});

describe('pitOpenHint', () => {
  it('says whether required stops are open', () => {
    expect(pitOpenHint({ pit_stops_open: null }, t)).toBeNull();
    expect(pitOpenHint({ pit_stops_open: 1 }, t)).toBe('1 required stop open');
    expect(pitOpenHint({ pit_stops_open: 0 }, t)).toBe('required stops made');
  });
});
