import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { COPIED_SHOWN_MS, copiedFeedback, copyText } from './copy';

describe('copyText', () => {
  it('puts the text on the clipboard', async () => {
    const writeText = vi.fn(async () => {});
    expect(await copyText('abc', { writeText })).toBe(true);
    expect(writeText).toHaveBeenCalledWith('abc');
  });

  it('fails without a clipboard or when it refuses', async () => {
    expect(await copyText('abc', undefined)).toBe(false);
    const writeText = vi.fn(async () => {
      throw new Error('not allowed');
    });
    expect(await copyText('abc', { writeText })).toBe(false);
  });
});

describe('copiedFeedback', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('says copied for two seconds, then goes back', () => {
    expect(COPIED_SHOWN_MS).toBe(2_000);
    const show = vi.fn();
    copiedFeedback(show).copied();
    expect(show).toHaveBeenLastCalledWith(true);
    vi.advanceTimersByTime(1_999);
    expect(show).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1);
    expect(show).toHaveBeenLastCalledWith(false);
  });

  it('starts the time again on a second copy', () => {
    const show = vi.fn();
    const feedback = copiedFeedback(show);
    feedback.copied();
    vi.advanceTimersByTime(1_500);
    feedback.copied();
    vi.advanceTimersByTime(1_500);
    expect(show).toHaveBeenLastCalledWith(true);
    vi.advanceTimersByTime(500);
    expect(show).toHaveBeenLastCalledWith(false);
    expect(show).toHaveBeenCalledTimes(3);
  });

  it('forgets the reset once cancelled', () => {
    const show = vi.fn();
    const feedback = copiedFeedback(show);
    feedback.copied();
    feedback.cancel();
    vi.advanceTimersByTime(10_000);
    expect(show).toHaveBeenCalledTimes(1);
  });
});
