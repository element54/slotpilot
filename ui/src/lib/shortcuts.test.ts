import { describe, expect, it } from 'vitest';
import { commandsFor } from './commands';
import { keysOf, shortcutFor, usesKey } from './shortcuts';

describe('shortcutFor', () => {
  it('starts with Enter, also the next run or heat', () => {
    expect(shortcutFor('Enter', commandsFor('race', 'setup'))).toBe('start');
    expect(shortcutFor('Enter', commandsFor('qualifying', 'between_runs'))).toBe('start');
    expect(shortcutFor('Enter', commandsFor('race', 'running'))).toBeNull();
    expect(shortcutFor('Enter', commandsFor('race', 'over'))).toBeNull();
  });

  it('pauses with Escape, also calling a countdown off', () => {
    expect(shortcutFor('Escape', commandsFor('race', 'running'))).toBe('pause');
    expect(shortcutFor('Escape', commandsFor('race', 'setup', false, true))).toBe('pause');
    expect(shortcutFor('Escape', commandsFor('race', 'paused'))).toBeNull();
    expect(shortcutFor('Escape', commandsFor('race', 'setup'))).toBeNull();
  });

  it('pauses and resumes with the space bar', () => {
    expect(shortcutFor(' ', commandsFor('race', 'running'))).toBe('pause');
    expect(shortcutFor(' ', commandsFor('race', 'paused'))).toBe('resume');
    expect(shortcutFor(' ', commandsFor('race', 'paused', false, true))).toBe('pause');
    expect(shortcutFor(' ', commandsFor('race', 'setup'))).toBeNull();
  });

  it('never ends, discards or restarts', () => {
    for (const key of ['e', 'd', 'r', 'Delete', 'Backspace']) {
      expect(shortcutFor(key, commandsFor('race', 'running'))).toBeNull();
    }
  });

  it('shows the help with a question mark', () => {
    expect(shortcutFor('?', [])).toBe('help');
  });
});

describe('keysOf', () => {
  it('names the keys shown on each button', () => {
    expect(keysOf('start')).toEqual(['enter']);
    expect(keysOf('pause')).toEqual(['space', 'escape']);
    expect(keysOf('resume')).toEqual(['space']);
    expect(keysOf('end')).toEqual([]);
  });
});

describe('usesKey', () => {
  it('leaves keys to fields being typed in', () => {
    for (const tag of ['INPUT', 'TEXTAREA', 'SELECT']) {
      expect(usesKey({ tagName: tag }, 'Enter')).toBe(true);
      expect(usesKey({ tagName: tag }, '1')).toBe(true);
    }
    expect(usesKey({ tagName: 'DIV', isContentEditable: true }, ' ')).toBe(true);
  });

  it('leaves Enter and space to focused buttons and links, which click them', () => {
    expect(usesKey({ tagName: 'BUTTON' }, 'Enter')).toBe(true);
    expect(usesKey({ tagName: 'A' }, ' ')).toBe(true);
    expect(usesKey({ tagName: 'BUTTON' }, 'Escape')).toBe(false);
    expect(usesKey({ tagName: 'BUTTON' }, '2')).toBe(false);
    expect(usesKey({ tagName: 'BODY' }, 'Enter')).toBe(false);
    expect(usesKey(null, ' ')).toBe(false);
  });
});
