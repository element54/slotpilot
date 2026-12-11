import { describe, expect, it } from 'vitest';
import { tabAfterKey } from './tabs';

describe('tabAfterKey', () => {
  const tabs = ['general', 'lanes', 'lights'];

  it('moves right and left in a circle', () => {
    expect(tabAfterKey(tabs, 'general', 'ArrowRight')).toBe('lanes');
    expect(tabAfterKey(tabs, 'lights', 'ArrowRight')).toBe('general');
    expect(tabAfterKey(tabs, 'general', 'ArrowLeft')).toBe('lights');
  });

  it('goes to the first and last tab with Home and End', () => {
    expect(tabAfterKey(tabs, 'lanes', 'Home')).toBe('general');
    expect(tabAfterKey(tabs, 'lanes', 'End')).toBe('lights');
  });

  it('ignores other keys', () => {
    expect(tabAfterKey(tabs, 'lanes', 'Enter')).toBeNull();
  });

  it('starts from the first tab when the current one is gone', () => {
    expect(tabAfterKey(tabs, 'chaos', 'ArrowRight')).toBe('lanes');
  });
});
