import { describe, expect, it } from 'vitest';
import { translate } from '../i18n';
import { isOn, messageText, switchSetting } from './settings';

describe('the settings of the blocks built in', () => {
  it("labels a field with SlotPilot's text in every language", () => {
    expect(messageText('view.lap')).toEqual({
      de: translate('de', 'view.lap'),
      en: translate('en', 'view.lap'),
    });
  });

  it('describes a switch, on unless said otherwise', () => {
    expect(switchSetting('caption', 'view.lap')).toEqual({
      type: 'switch',
      key: 'caption',
      label: messageText('view.lap'),
      default: true,
    });
    expect(switchSetting('to_go', 'view.lap', false).default).toBe(false);
  });

  it('reads a switch, and the fallback for anything but yes or no', () => {
    expect(isOn({ caption: false }, 'caption')).toBe(false);
    expect(isOn({ caption: true }, 'caption', false)).toBe(true);
    expect(isOn({}, 'caption')).toBe(true);
    expect(isOn({ caption: 'no' }, 'caption', false)).toBe(false);
  });
});
