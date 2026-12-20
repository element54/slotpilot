import { describe, expect, it } from 'vitest';
import { type AwakeEnv, keepAwake } from './keepAwake';

/** A lock as the browser hands it, which the test can let go as the
 * system does. */
interface FakeSentinel {
  released: boolean;
  release(): Promise<void>;
  addEventListener(type: 'release', listener: () => void): void;
  /** The system lets it go. */
  lose(): void;
}

/** A browser to try `keepAwake` in; `hold` keeps each request open until
 * the test answers it. */
function fakeEnv(withLock: boolean, refuses = false, hold = false) {
  const state = {
    shown: true,
    requests: 0,
    released: 0,
    videos: 0,
    videosStopped: 0,
    listener: null as (() => void) | null,
    locks: [] as FakeSentinel[],
    open: [] as (() => void)[],
  };
  const sentinel = (): FakeSentinel => {
    const listeners: (() => void)[] = [];
    const lock: FakeSentinel = {
      released: false,
      release: async () => {
        if (lock.released) return;
        lock.released = true;
        state.released++;
        listeners.forEach((listener) => listener());
      },
      addEventListener: (_type, listener) => void listeners.push(listener),
      lose: () => {
        lock.released = true;
        listeners.forEach((listener) => listener());
      },
    };
    state.locks.push(lock);
    return lock;
  };
  const env: AwakeEnv = {
    wakeLock: withLock
      ? {
          request: () => {
            state.requests++;
            if (refuses) return Promise.reject(new Error('NotAllowedError'));
            if (!hold) return Promise.resolve(sentinel());
            return new Promise((answer) => state.open.push(() => answer(sentinel())));
          },
        }
      : null,
    visible: () => state.shown,
    onVisibility: (listener) => {
      state.listener = listener;
      return () => (state.listener = null);
    },
    playVideo: () => {
      state.videos++;
      return () => void state.videosStopped++;
    },
  };
  return { env, state };
}

const settle = () => new Promise((done) => setTimeout(done, 0));

describe('keepAwake', () => {
  it('takes the wake lock, again when the page shows again, and lets it go', async () => {
    const { env, state } = fakeEnv(true);
    const stop = keepAwake(env);
    await settle();
    expect(state.requests).toBe(1);
    state.shown = false;
    state.listener?.();
    state.shown = true;
    state.listener?.();
    await settle();
    expect(state.requests).toBe(2);
    stop();
    await settle();
    expect(state.released).toBe(1);
    expect(state.listener).toBeNull();
    expect(state.videos).toBe(0);
  });

  it('plays the video without a wake lock', () => {
    const { env, state } = fakeEnv(false);
    const stop = keepAwake(env);
    expect(state.videos).toBe(1);
    stop();
    expect(state.videosStopped).toBe(1);
  });

  it('plays the video when the browser refuses the wake lock', async () => {
    const { env, state } = fakeEnv(true, true);
    const stop = keepAwake(env);
    await settle();
    expect(state.videos).toBe(1);
    stop();
    expect(state.videosStopped).toBe(1);
  });

  it('lets go of a lock that comes only after it was stopped', async () => {
    const { env, state } = fakeEnv(true);
    const stop = keepAwake(env);
    stop();
    await settle();
    expect(state.released).toBe(1);
  });

  it('takes the lock again when the system lets it go while the page shows', async () => {
    const { env, state } = fakeEnv(true);
    const stop = keepAwake(env);
    await settle();
    state.locks[0].lose();
    await settle();
    expect(state.requests).toBe(2);
    expect(state.locks[1].released).toBe(false);
    stop();
    await settle();
    expect(state.locks[1].released).toBe(true);
    expect(state.videos).toBe(0);
  });

  it('waits for the page to show again when the lock went with it', async () => {
    const { env, state } = fakeEnv(true);
    keepAwake(env);
    await settle();
    state.shown = false;
    state.locks[0].lose();
    state.listener?.();
    await settle();
    expect(state.requests).toBe(1);
    state.shown = true;
    state.listener?.();
    await settle();
    expect(state.requests).toBe(2);
  });

  it('asks for one lock at a time', async () => {
    const { env, state } = fakeEnv(true, false, true);
    const stop = keepAwake(env);
    for (const shown of [false, true, false, true]) {
      state.shown = shown;
      state.listener?.();
    }
    expect(state.requests).toBe(1);
    state.open[0]();
    await settle();
    expect(state.locks[0].released).toBe(false);
    stop();
    await settle();
    expect(state.released).toBe(1);
  });

  it('asks again when the lock handed was let go on the way', async () => {
    const { env, state } = fakeEnv(true, false, true);
    keepAwake(env);
    state.shown = false;
    state.listener?.();
    state.shown = true;
    state.listener?.();
    // Hidden meanwhile: the browser let the lock go before handing it.
    state.open[0]();
    state.locks[0].released = true;
    await settle();
    expect(state.requests).toBe(2);
  });
});
