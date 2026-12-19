import { describe, expect, it } from 'vitest';
import { browserSettingsToSave, checkedTargets } from './browserSettings';

const presets = [{ slug: 'tv' }, { slug: 'tower' }];

describe('browserSettingsToSave', () => {
  it('sends the start page first, then the presets in the order of the list', () => {
    expect(browserSettingsToSave(true, ['tower', 'tv'], presets)).toEqual({
      open: [{ kind: 'home' }, { kind: 'preset', slug: 'tv' }, { kind: 'preset', slug: 'tower' }],
    });
    expect(browserSettingsToSave(false, ['tower'], presets)).toEqual({
      open: [{ kind: 'preset', slug: 'tower' }],
    });
  });

  it('sends an empty list when nothing is ticked', () => {
    expect(browserSettingsToSave(false, [], presets)).toEqual({ open: [] });
  });

  it('leaves out a preset that is not in the list', () => {
    expect(browserSettingsToSave(false, ['gone', 'tv'], presets)).toEqual({
      open: [{ kind: 'preset', slug: 'tv' }],
    });
  });
});

describe('checkedTargets', () => {
  it('ticks the start page and the saved presets', () => {
    expect(
      checkedTargets(
        {
          open: [{ kind: 'preset', slug: 'tower' }, { kind: 'home' }],
        },
        presets,
      ),
    ).toEqual({ home: true, presets: ['tower'] });
  });

  it('ticks nothing for an empty list', () => {
    expect(checkedTargets({ open: [] }, presets)).toEqual({ home: false, presets: [] });
  });

  it('does not tick a preset that is gone', () => {
    expect(
      checkedTargets(
        {
          open: [
            { kind: 'preset', slug: 'gone' },
            { kind: 'preset', slug: 'tv' },
          ],
        },
        presets,
      ),
    ).toEqual({ home: false, presets: ['tv'] });
  });
});
