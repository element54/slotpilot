import { describe, expect, it } from 'vitest';
import { translate } from '../i18n';
import {
  choiceSetting,
  chosen,
  isOn,
  messageText,
  numberOf,
  numberSetting,
  switchSetting,
  textOf,
  textSetting,
} from './settings';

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

describe('the settings of other kinds', () => {
  it('describes a text with its most characters, and its help if given', () => {
    expect(textSetting('text', 'view.lap', 500)).toEqual({
      type: 'text',
      key: 'text',
      label: messageText('view.lap'),
      max_length: 500,
    });
    expect(textSetting('text', 'view.lap', 80, 'view.lanes').help).toEqual(
      messageText('view.lanes'),
    );
  });

  it('describes a whole number in its range', () => {
    expect(numberSetting('count', 'view.lap', { min: 1, max: 12, value: 5 })).toEqual({
      type: 'number',
      key: 'count',
      label: messageText('view.lap'),
      default: 5,
      min: 1,
      max: 12,
      step: 1,
    });
  });

  it('describes a choice, the first option by default', () => {
    expect(
      choiceSetting('fit', 'view.lap', [
        ['contain', 'view.lanes'],
        ['cover', 'view.lap'],
      ]),
    ).toEqual({
      type: 'choice',
      key: 'fit',
      label: messageText('view.lap'),
      default: 'contain',
      options: [
        { value: 'contain', label: messageText('view.lanes') },
        { value: 'cover', label: messageText('view.lap') },
      ],
    });
    const later = choiceSetting(
      'size',
      'view.lap',
      [
        ['small', 'view.lap'],
        ['title', 'view.lap'],
      ],
      'title',
    );
    expect(later.default).toBe('title');
  });

  it('reads a choice, a text and a number, each with what holds otherwise', () => {
    const values = ['left', 'center'] as const;
    expect(chosen({ align: 'center' }, 'align', values)).toBe('center');
    expect(chosen({ align: 'middle' }, 'align', values)).toBe('left');
    expect(chosen({}, 'align', values)).toBe('left');
    expect(chosen({}, 'align', values, 'center')).toBe('center');
    expect(textOf({ text: 'Club night' }, 'text')).toBe('Club night');
    expect(textOf({ text: 3 }, 'text')).toBe('');
    const range = { min: 1, max: 12, value: 5 };
    expect(numberOf({ count: 3 }, 'count', range)).toBe(3);
    expect(numberOf({ count: 40 }, 'count', range)).toBe(12);
    expect(numberOf({ count: 0 }, 'count', range)).toBe(1);
    expect(numberOf({ count: 2.6 }, 'count', range)).toBe(3);
    expect(numberOf({ count: 'many' }, 'count', range)).toBe(5);
  });
});
