import { describe, expect, it, vi } from 'vitest';
import { focusReturn } from './modal';

const button = (isConnected = true) => ({ focus: vi.fn(), isConnected });

describe('focusReturn', () => {
  it('puts the focus back where it was before the dialog opened', () => {
    const opener = button();
    const restore = focusReturn(opener);
    expect(opener.focus).not.toHaveBeenCalled();
    restore();
    expect(opener.focus).toHaveBeenCalledTimes(1);
  });

  it('puts it back only once, closed and unmounted alike', () => {
    const opener = button();
    const restore = focusReturn(opener);
    restore();
    restore();
    expect(opener.focus).toHaveBeenCalledTimes(1);
  });

  it('leaves the focus alone when the opener left the page meanwhile', () => {
    const opener = button(false);
    focusReturn(opener)();
    expect(opener.focus).not.toHaveBeenCalled();
  });

  it('does nothing when nothing had the focus', () => {
    expect(() => focusReturn(null)()).not.toThrow();
    expect(() => focusReturn({})()).not.toThrow();
  });
});
