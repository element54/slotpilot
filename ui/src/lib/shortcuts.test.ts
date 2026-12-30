import { describe, expect, it, vi } from 'vitest';
import { commandsFor } from './commands';
import { isField, keysOf, releaseFocus, shortcutFor, usesKey } from './shortcuts';

describe('shortcutFor', () => {
  it('starts with Enter, also the next run or heat', () => {
    expect(shortcutFor('Enter', commandsFor('race', 'setup'))).toBe('start');
    expect(shortcutFor('Enter', commandsFor('qualifying', 'between_runs'))).toBe('start');
    expect(shortcutFor('Enter', commandsFor('race', 'running'))).toBeNull();
    expect(shortcutFor('Enter', commandsFor('race', 'over'))).toBeNull();
  });

  it('pauses with Escape, also calling a countdown off', () => {
    expect(shortcutFor('Escape', commandsFor('race', 'running'))).toBe('pause');
    expect(shortcutFor('Escape', commandsFor('race', 'setup', null, true))).toBe('pause');
    expect(shortcutFor('Escape', commandsFor('race', 'paused'))).toBeNull();
    expect(shortcutFor('Escape', commandsFor('race', 'setup'))).toBeNull();
  });

  it('pauses and resumes with the space bar', () => {
    expect(shortcutFor(' ', commandsFor('race', 'running'))).toBe('pause');
    expect(shortcutFor(' ', commandsFor('race', 'paused'))).toBe('resume');
    expect(shortcutFor(' ', commandsFor('race', 'paused', null, true))).toBe('pause');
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

  it('tells fields from buttons', () => {
    expect(isField({ tagName: 'INPUT' })).toBe(true);
    expect(isField({ tagName: 'BUTTON' })).toBe(false);
    expect(isField(null)).toBe(false);
  });
});

describe('releaseFocus', () => {
  /** A click on what stands in a button, if in one. */
  const click = (detail: number, inButton = true) => {
    const blur = vi.fn();
    const closest = (selector: string) => (inButton && selector === 'button' ? { blur } : null);
    releaseFocus({ detail, target: { closest } as unknown as EventTarget });
    return blur;
  };

  it('takes the focus from a button clicked by mouse or finger, so that space pauses', () => {
    expect(click(1)).toHaveBeenCalledTimes(1);
    expect(click(2)).toHaveBeenCalledTimes(1);
  });

  it('says whether it did, so that nothing else takes the focus instead', () => {
    const closest = () => ({ blur: vi.fn() });
    const released = (detail: number) =>
      releaseFocus({ detail, target: { closest } as unknown as EventTarget });
    expect(released(1)).toBe(true);
    expect(released(0)).toBe(false);
    expect(releaseFocus({ detail: 1, target: null })).toBe(false);
  });

  it('leaves it to a button pressed by the keyboard', () => {
    expect(click(0)).not.toHaveBeenCalled();
  });

  it('takes it from nothing else, as a list to choose from would close', () => {
    expect(click(1, false)).not.toHaveBeenCalled();
    expect(() => releaseFocus({ detail: 1, target: null })).not.toThrow();
  });
});
