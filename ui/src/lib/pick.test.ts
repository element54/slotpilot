import { describe, expect, it } from 'vitest';
import type { ComboOption } from './combo';
import { idEntries, pickFromText, pickOptions, pickPlaceholder, pickText } from './pick';

const entries: ComboOption[] = [
  { value: '', text: '– no driver –' },
  { value: 'team:1', text: 'Red Bulls', group: 'Teams' },
  { value: 'driver:1', text: 'Anna', group: 'Drivers' },
  { value: 'driver:2', text: 'Annette', group: 'Drivers' },
  { value: 'driver:3', text: 'Bert', group: 'Drivers', disabled: true },
];

describe('pickOptions', () => {
  it('shows every entry for an empty query', () => {
    expect(pickOptions(entries, '')).toBe(entries);
    expect(pickOptions(entries, '  ')).toBe(entries);
  });

  it('narrows to entries containing the query, in any case', () => {
    expect(pickOptions(entries, 'ANN').map((e) => e.value)).toEqual(['driver:1', 'driver:2']);
    expect(pickOptions(entries, 'bul').map((e) => e.value)).toEqual(['team:1']);
    expect(pickOptions(entries, 'ette').map((e) => e.value)).toEqual(['driver:2']);
  });

  it('finds nothing for text no entry contains', () => {
    expect(pickOptions(entries, 'zed')).toEqual([]);
  });

  it('copes with long lists', () => {
    const many = Array.from({ length: 5000 }, (_, i) => ({
      value: String(i),
      text: `Driver ${i}`,
    }));
    expect(pickOptions(many, 'driver 4999').map((e) => e.value)).toEqual(['4999']);
    // 123, 1230–1239, 1123, 2123, 3123, 4123
    expect(pickOptions(many, '123')).toHaveLength(15);
  });
});

describe('pickText', () => {
  it('shows the chosen entry', () => {
    expect(pickText(entries, 'driver:2')).toBe('Annette');
  });

  it('shows nothing for the empty choice or a value not offered', () => {
    expect(pickText(entries, '')).toBe('');
    expect(pickText(entries, 'driver:9')).toBe('');
  });
});

describe('pickPlaceholder', () => {
  it('is the empty choice text, if there is one', () => {
    expect(pickPlaceholder(entries)).toBe('– no driver –');
    expect(pickPlaceholder(entries.slice(1))).toBeUndefined();
  });
});

describe('pickFromText', () => {
  it('takes the entry the text names in full, in any case', () => {
    expect(pickFromText(entries, 'anna', 'team:1')).toBe('driver:1');
    expect(pickFromText(entries, '  ANNETTE ', '')).toBe('driver:2');
  });

  it('keeps the current value for text that names no entry', () => {
    expect(pickFromText(entries, 'Ann', 'team:1')).toBe('team:1');
    expect(pickFromText(entries, 'nobody', '')).toBe('');
  });

  it('never takes a disabled entry', () => {
    expect(pickFromText(entries, 'Bert', 'driver:1')).toBe('driver:1');
  });

  it('takes the empty choice for empty text when the list offers one', () => {
    expect(pickFromText(entries, '', 'driver:1')).toBe('');
    expect(pickFromText(entries.slice(1), ' ', 'driver:1')).toBe('driver:1');
  });
});

describe('idEntries', () => {
  const drivers = [
    { id: 4, name: 'Anna' },
    { id: 7, name: 'Bert' },
  ];

  it('keeps the id as the value and the name as the text', () => {
    expect(idEntries(drivers)).toEqual([
      { value: '4', text: 'Anna' },
      { value: '7', text: 'Bert' },
    ]);
  });

  it('puts a prefix before the id and the entries in a group', () => {
    expect(idEntries(drivers, { prefix: 'driver:', group: 'Drivers' })[1]).toEqual({
      value: 'driver:7',
      text: 'Bert',
      group: 'Drivers',
    });
  });
});
