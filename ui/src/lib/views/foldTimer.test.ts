import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FOLD_AFTER_MS, FoldTimer } from './foldTimer';

describe('FoldTimer', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const timer = () => {
    const fold = vi.fn();
    const use = { held: false };
    const counted = new FoldTimer(fold, () => use.held);
    counted.start();
    return { fold, use, counted };
  };

  it('folds once, 8 s after they came out', () => {
    const { fold } = timer();
    expect(FOLD_AFTER_MS).toBe(8_000);
    vi.advanceTimersByTime(7_900);
    expect(fold).not.toHaveBeenCalled();
    vi.advanceTimersByTime(100);
    expect(fold).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(20_000);
    expect(fold).toHaveBeenCalledTimes(1);
  });

  it('begins anew with each use', () => {
    const { fold, counted } = timer();
    vi.advanceTimersByTime(7_000);
    counted.use();
    vi.advanceTimersByTime(7_900);
    expect(fold).not.toHaveBeenCalled();
    vi.advanceTimersByTime(250);
    expect(fold).toHaveBeenCalledTimes(1);
  });

  it('does not run while a question is open, and begins anew after it', () => {
    const { fold, use } = timer();
    vi.advanceTimersByTime(7_000);
    use.held = true;
    vi.advanceTimersByTime(60_000);
    expect(fold).not.toHaveBeenCalled();
    use.held = false;
    vi.advanceTimersByTime(7_750);
    expect(fold).not.toHaveBeenCalled();
    vi.advanceTimersByTime(250);
    expect(fold).toHaveBeenCalledTimes(1);
  });

  it('folds nothing once stopped', () => {
    const { fold, counted } = timer();
    counted.stop();
    vi.advanceTimersByTime(60_000);
    expect(fold).not.toHaveBeenCalled();
  });
});
