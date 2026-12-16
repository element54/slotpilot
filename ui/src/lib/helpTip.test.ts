import { describe, expect, it, vi } from 'vitest';
import { EDGE, GAP, helpAfter, helpClosed, helpOpened, helpPlace, type HelpState } from './helpTip';

describe('helpAfter', () => {
  const mouse = { kind: 'click', keyboard: false } as const;
  const key = { kind: 'click', keyboard: true } as const;

  it('shows the text while the mouse is over it', () => {
    expect(helpAfter('closed', { kind: 'enter' })).toBe('peek');
    expect(helpAfter('peek', { kind: 'leave' })).toBe('closed');
  });

  it('keeps it open after a click until the next click', () => {
    expect(helpAfter('peek', mouse)).toBe('pinned');
    expect(helpAfter('pinned', { kind: 'leave' })).toBe('pinned');
    expect(helpAfter('pinned', { kind: 'enter' })).toBe('pinned');
    expect(helpAfter('pinned', mouse)).toBe('closed');
  });

  it('opens and closes with a tap, which has no hover', () => {
    expect(helpAfter('closed', mouse)).toBe('pinned');
    expect(helpAfter('pinned', mouse)).toBe('closed');
  });

  it('toggles with Enter or Space, also a text the focus shows', () => {
    expect(helpAfter('closed', key)).toBe('pinned');
    expect(helpAfter('pinned', key)).toBe('closed');
    expect(helpAfter('peek', key)).toBe('closed');
  });

  it('closes on Escape or a click elsewhere, however it opened', () => {
    for (const state of ['closed', 'peek', 'pinned'] as HelpState[]) {
      expect(helpAfter(state, { kind: 'close' })).toBe('closed');
    }
  });
});

describe('helpPlace', () => {
  const window = { width: 360, height: 640 };
  const size = { width: 200, height: 100 };
  const at = (left: number, top: number) => ({
    left,
    top,
    right: left + 16,
    bottom: top + 16,
  });

  it('goes below the button, centred on it', () => {
    expect(helpPlace(at(172, 100), size, window)).toEqual({
      left: 80,
      top: 116 + GAP,
      above: false,
    });
  });

  it('stays inside the window at its sides', () => {
    expect(helpPlace(at(4, 100), size, window).left).toBe(EDGE);
    expect(helpPlace(at(340, 100), size, window).left).toBe(360 - EDGE - 200);
  });

  it('goes above the button when there is no room below', () => {
    expect(helpPlace(at(172, 580), size, window)).toEqual({
      left: 80,
      top: 580 - GAP - 100,
      above: true,
    });
  });

  it('stays below when there is even less room above', () => {
    const tall = { width: 200, height: 600 };
    const place = helpPlace(at(172, 200), tall, window);
    expect(place.above).toBe(false);
    expect(place.top).toBe(216 + GAP);
  });

  it('never starts above the window', () => {
    const tall = { width: 200, height: 600 };
    const place = helpPlace(at(172, 500), tall, window);
    expect(place.above).toBe(true);
    expect(place.top).toBe(EDGE);
  });
});

describe('helpOpened', () => {
  it('closes the help that was open before', () => {
    const first = vi.fn();
    const second = vi.fn();
    helpOpened(first);
    helpOpened(first);
    expect(first).not.toHaveBeenCalled();
    helpOpened(second);
    expect(first).toHaveBeenCalledOnce();
    helpClosed(second);
    helpOpened(first);
    expect(second).not.toHaveBeenCalled();
    helpClosed(first);
  });

  it('forgets a help that closed on its own', () => {
    const first = vi.fn();
    const second = vi.fn();
    helpOpened(first);
    helpClosed(first);
    helpOpened(second);
    expect(first).not.toHaveBeenCalled();
    helpClosed(second);
  });
});
