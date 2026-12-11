import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { poll, type Page } from './poll';

class FakePage extends EventTarget implements Page {
  hidden = false;
  show(hidden: boolean) {
    this.hidden = hidden;
    this.dispatchEvent(new Event('visibilitychange'));
  }
}

describe('poll', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('asks at once and then every interval until stopped', async () => {
    const work = vi.fn();
    const stop = poll(work, 1000, { page: new FakePage() });
    expect(work).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(2500);
    expect(work).toHaveBeenCalledTimes(3);
    stop();
    await vi.advanceTimersByTimeAsync(5000);
    expect(work).toHaveBeenCalledTimes(3);
  });

  it('does not ask again while an answer is still awaited', async () => {
    let finish = () => {};
    const work = vi.fn(() => new Promise<void>((resolve) => (finish = resolve)));
    poll(work, 1000, { page: new FakePage() });
    await vi.advanceTimersByTimeAsync(3000);
    expect(work).toHaveBeenCalledTimes(1);
    finish();
    await vi.advanceTimersByTimeAsync(1000);
    expect(work).toHaveBeenCalledTimes(2);
  });

  it('rests while the page is hidden and asks at once when it shows again', async () => {
    const page = new FakePage();
    const work = vi.fn();
    const stop = poll(work, 1000, { page });
    page.show(true);
    await vi.advanceTimersByTimeAsync(5000);
    expect(work).toHaveBeenCalledTimes(1);
    page.show(false);
    expect(work).toHaveBeenCalledTimes(2);
    stop();
    page.show(true);
    page.show(false);
    expect(work).toHaveBeenCalledTimes(2);
  });

  it('goes on while hidden where something must keep being asked for', async () => {
    const page = new FakePage();
    page.hidden = true;
    const work = vi.fn();
    poll(work, 1000, { page, whileHidden: true });
    await vi.advanceTimersByTimeAsync(2000);
    expect(work).toHaveBeenCalledTimes(3);
  });

  it('can wait for the first interval', async () => {
    const work = vi.fn();
    poll(work, 1000, { page: new FakePage(), immediately: false });
    expect(work).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1000);
    expect(work).toHaveBeenCalledTimes(1);
  });
});
