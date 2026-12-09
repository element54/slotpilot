import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Connection, probeUrl } from './connection.svelte';

/** A stand-in for the browser's WebSocket that tests open and close. */
class FakeSocket {
  static all: FakeSocket[] = [];
  static readonly OPEN = 1;
  readyState = 0;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;

  constructor(readonly url: string) {
    FakeSocket.all.push(this);
  }

  send() {}

  close() {
    this.onclose?.();
  }

  /** The connection fails or ends, as when the service stops. */
  drop() {
    this.readyState = 3;
    this.onclose?.();
  }
}

beforeEach(() => {
  FakeSocket.all = [];
  vi.useFakeTimers();
  vi.stubGlobal('WebSocket', FakeSocket);
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

describe('Connection', () => {
  it('opens a new socket only once the service answers again', async () => {
    let up = false;
    const reachable = vi.fn(async () => up);
    new Connection('ws://host/ws', reachable);
    expect(FakeSocket.all).toHaveLength(1);

    FakeSocket.all[0].drop();
    // While the service is down, only the cheap check is repeated: each
    // failed socket would make some browsers wait longer for the next.
    await vi.advanceTimersByTimeAsync(5_000);
    expect(FakeSocket.all).toHaveLength(1);
    expect(reachable.mock.calls.length).toBeGreaterThanOrEqual(4);

    up = true;
    await vi.advanceTimersByTimeAsync(1_000);
    expect(FakeSocket.all).toHaveLength(2);
    expect(FakeSocket.all[1].url).toBe('ws://host/ws');
  });

  it('stops checking once a reconnect opened a socket', async () => {
    const reachable = vi.fn(async () => false);
    const connection = new Connection('ws://host/ws', reachable);
    FakeSocket.all[0].drop();
    await vi.advanceTimersByTimeAsync(1_000);

    connection.reconnect();
    const calls = reachable.mock.calls.length;
    await vi.advanceTimersByTimeAsync(5_000);
    expect(reachable.mock.calls.length).toBe(calls);
    expect(FakeSocket.all).toHaveLength(2);
  });
});

describe('probeUrl', () => {
  it('asks the API of the service the socket goes to', () => {
    expect(probeUrl('ws://host:8080/ws')).toBe('http://host:8080/api/me');
    expect(probeUrl('wss://host/ws')).toBe('https://host/api/me');
  });
});
