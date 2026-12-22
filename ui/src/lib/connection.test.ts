import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Connection, probeUrl, SILENCE_LIMIT_MS } from './connection.svelte';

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

  sent: string[] = [];
  closedWith: number | undefined | null = null;

  send(text: string) {
    this.sent.push(text);
  }

  /** As for a dead connection: `onclose` may come much later. */
  close(code?: number) {
    this.closedWith = code;
    this.readyState = 2;
  }

  open() {
    this.readyState = 1;
    this.onopen?.();
  }

  /** The service sends `message`. */
  receive(message: object) {
    this.onmessage?.({ data: JSON.stringify(message) });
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
    new Connection('ws://host/ws', 'control', reachable);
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
    expect(FakeSocket.all[1].url).toBe('ws://host/ws?display=control');
  });

  it('stops checking once a reconnect opened a socket', async () => {
    const reachable = vi.fn(async () => false);
    const connection = new Connection('ws://host/ws', 'control', reachable);
    FakeSocket.all[0].drop();
    await vi.advanceTimersByTimeAsync(1_000);

    connection.reconnect();
    FakeSocket.all[1].open();
    const calls = reachable.mock.calls.length;
    await vi.advanceTimersByTimeAsync(5_000);
    expect(reachable.mock.calls.length).toBe(calls);
    expect(FakeSocket.all).toHaveLength(2);
  });
});

describe('Connection messages', () => {
  it('keeps the status apart from the snapshots, also across a reconnect', () => {
    const connection = new Connection('ws://host/ws', 'control', async () => true);
    FakeSocket.all[0].receive({ type: 'status', speech: { output: 'off' } });
    FakeSocket.all[0].receive({ type: 'snapshot', state: 'setup' });
    expect(connection.status?.speech.output).toBe('off');
    expect(connection.snapshot?.state).toBe('setup');

    // Snapshots come often, the status only when it changes.
    FakeSocket.all[0].receive({ type: 'snapshot', state: 'running' });
    expect(connection.snapshot?.state).toBe('running');
    expect(connection.status?.speech.output).toBe('off');

    // A new socket, e.g. after logging in, gets both again.
    connection.reconnect();
    FakeSocket.all[1].receive({ type: 'status', speech: { output: 'browser' } });
    FakeSocket.all[1].receive({ type: 'snapshot', state: 'paused' });
    expect(connection.status?.speech.output).toBe('browser');
    expect(connection.snapshot?.state).toBe('paused');
  });
});

describe('Connection with a replay', () => {
  const frame = (change: object = {}) => ({
    type: 'replay',
    replay: { result: 7, scope: 'all', at_ms: 0, speed: 1, events: [], ...change },
  });

  it('keeps the replay apart from the race, and its events from the race events', () => {
    const connection = new Connection('ws://host/ws', 'tv', async () => true);
    const race = vi.fn();
    const replayed = vi.fn();
    connection.onannouncements = race;
    connection.onreplayevents = replayed;
    const socket = FakeSocket.all[0];
    socket.receive({ type: 'snapshot', state: 'setup' });
    socket.receive(frame());
    expect(connection.replay?.result).toBe(7);
    expect(connection.snapshot?.state).toBe('setup');
    expect(replayed).not.toHaveBeenCalled();
    const lap = { kind: 'lap_completed', lane: 0 };
    socket.receive(frame({ at_ms: 4_000, events: [lap] }));
    expect(replayed).toHaveBeenCalledWith([lap]);
    expect(race).not.toHaveBeenCalled();
    socket.receive({ type: 'replay', replay: null });
    expect(connection.replay).toBeNull();
  });

  it('forgets a replay on every display that ended while it reconnected', () => {
    const connection = new Connection('ws://host/ws', 'tv', async () => true);
    FakeSocket.all[0].receive(frame());
    connection.reconnect();
    FakeSocket.all[1].receive({ type: 'snapshot', state: 'setup' });
    expect(connection.replay).toBeNull();
  });

  it('asks for its own replay where it stood when it connects anew', () => {
    const connection = new Connection(
      'ws://host/ws',
      'tv',
      async () => true,
      undefined,
      (self) => (self.replay ? `replay=7&at_ms=${self.replay.at_ms}` : 'replay=7'),
    );
    expect(FakeSocket.all[0].url).toBe('ws://host/ws?display=tv&replay=7');
    FakeSocket.all[0].receive(frame({ scope: 'own', at_ms: 9_000 }));
    connection.reconnect();
    expect(FakeSocket.all[1].url).toBe('ws://host/ws?display=tv&replay=7&at_ms=9000');
    // Its own replay is no race on every display: no snapshot comes, and
    // it stays until the next frame.
    expect(connection.replay?.scope).toBe('own');
  });

  it('remembers that the result to replay does not exist, unlike other errors', async () => {
    const connection = new Connection(
      'ws://host/ws',
      'tv',
      async () => true,
      undefined,
      () => 'replay=7',
    );
    FakeSocket.all[0].open();
    FakeSocket.all[0].receive({ type: 'error', code: 'not_allowed' });
    expect(connection.refusedReplay).toBeNull();
    FakeSocket.all[0].receive({ type: 'error', code: 'unknown_result' });
    expect(connection.refusedReplay).toBe('unknown_result');
    await vi.advanceTimersByTimeAsync(5_000);
    expect(connection.error).toBeNull();
    expect(connection.refusedReplay).toBe('unknown_result');
  });

  it('counts the refusals, also of the same reason twice', () => {
    const connection = new Connection('ws://host/ws', 'tv', async () => true);
    FakeSocket.all[0].open();
    expect(connection.refusals).toBe(0);
    FakeSocket.all[0].receive({ type: 'error', code: 'invalid' });
    FakeSocket.all[0].receive({ type: 'error', code: 'invalid' });
    expect(connection.refusals).toBe(2);
  });

  it('remembers that the result to replay has nothing to play', () => {
    const connection = new Connection(
      'ws://host/ws',
      'tv',
      async () => true,
      undefined,
      () => 'replay=7',
    );
    FakeSocket.all[0].open();
    FakeSocket.all[0].receive({ type: 'error', code: 'nothing_to_replay' });
    expect(connection.refusedReplay).toBe('nothing_to_replay');
  });
});

describe('Connection that goes silent', () => {
  const heartbeat = { type: 'heartbeat' };
  const command = { type: 'start' } as const;

  /** An open connection, and what its page and service do. */
  function connected(reachable: (signal: AbortSignal) => Promise<boolean> = async () => true) {
    let wake = () => {};
    const check = vi.fn(reachable);
    const connection = new Connection(
      'ws://host/ws',
      'sport 1,2',
      check,
      (listener) => (wake = listener),
    );
    const socket = FakeSocket.all[0];
    socket.open();
    socket.receive({ type: 'snapshot', state: 'setup' });
    return { connection, socket, check, wake: () => wake() };
  }

  let slept = 0;
  beforeEach(() => {
    slept = 0;
    const now = performance.now.bind(performance);
    vi.spyOn(performance, 'now').mockImplementation(() => now() + slept);
  });
  afterEach(() => void vi.restoreAllMocks());

  /** The page sleeps for `ms`: the clock goes on, but no timer runs. */
  const sleep = (ms: number) => (slept += ms);

  /** Lets timers without a delay run. */
  const soon = () => vi.advanceTimersByTimeAsync(10);

  it('names the page to the service', () => {
    connected();
    expect(FakeSocket.all[0].url).toBe('ws://host/ws?display=sport%201%2C2');
  });

  it('stays while heartbeats come, also after a short stall', async () => {
    const { connection, socket } = connected();
    for (let i = 0; i < 10; i++) {
      await vi.advanceTimersByTimeAsync(2_000);
      socket.receive(heartbeat);
    }
    await vi.advanceTimersByTimeAsync(5_900);
    expect(connection.connected).toBe(true);
    socket.receive(heartbeat);
    await vi.advanceTimersByTimeAsync(5_900);
    expect(connection.connected).toBe(true);
    expect(FakeSocket.all).toHaveLength(1);
  });

  it('connects anew without waiting for the close of the dead socket', async () => {
    const { connection, socket } = connected();
    await vi.advanceTimersByTimeAsync(SILENCE_LIMIT_MS - 1);
    expect(connection.connected).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(connection.connected).toBe(false);
    expect(socket.closedWith).toBe(4000);
    // The last picture stays.
    expect(connection.snapshot?.state).toBe('setup');

    await soon();
    expect(FakeSocket.all).toHaveLength(2);
    FakeSocket.all[1].open();
    FakeSocket.all[1].receive({ type: 'snapshot', state: 'running' });
    expect(connection.connected).toBe(true);
    expect(connection.snapshot?.state).toBe('running');
  });

  it('ignores what the old socket still brings', async () => {
    const { connection, socket } = connected();
    const announced = vi.fn();
    connection.onannouncements = announced;
    await vi.advanceTimersByTimeAsync(SILENCE_LIMIT_MS);
    await soon();
    FakeSocket.all[1].open();
    FakeSocket.all[1].receive({ type: 'snapshot', state: 'running' });

    socket.receive({ type: 'announcements', events: [{ kind: 'race_started' }] });
    socket.receive({ type: 'snapshot', state: 'paused' });
    socket.onopen?.();
    socket.drop();
    await vi.advanceTimersByTimeAsync(1_500);
    expect(announced).not.toHaveBeenCalled();
    expect(connection.snapshot?.state).toBe('running');
    expect(connection.connected).toBe(true);
    expect(FakeSocket.all).toHaveLength(2);
  });

  it('gives up a check that hangs and tries again at once', async () => {
    const signals: AbortSignal[] = [];
    let hangs = true;
    const { check } = connected((signal) => {
      signals.push(signal);
      return hangs ? new Promise(() => {}) : Promise.resolve(true);
    });
    await vi.advanceTimersByTimeAsync(SILENCE_LIMIT_MS);
    await soon();
    expect(check).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(2_000);
    await soon();
    expect(check).toHaveBeenCalledTimes(2);
    expect(signals[0].aborted).toBe(true);
    expect(signals[1].aborted).toBe(false);
    hangs = false;
    await vi.advanceTimersByTimeAsync(2_000);
    await soon();
    expect(FakeSocket.all).toHaveLength(2);
  });

  it('gives up a socket that does not open', async () => {
    const { connection, socket } = connected();
    socket.drop();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(FakeSocket.all).toHaveLength(2);
    await vi.advanceTimersByTimeAsync(3_000);
    await soon();
    expect(FakeSocket.all[1].closedWith).not.toBeNull();
    expect(FakeSocket.all).toHaveLength(3);
    // The given up one opens after all.
    FakeSocket.all[1].open();
    expect(connection.connected).toBe(false);
    FakeSocket.all[2].open();
    expect(connection.connected).toBe(true);
  });

  it('raises no false alarm for a tab whose timers slept', async () => {
    const { connection, socket } = connected();
    sleep(60_000);
    // The timer comes a minute late, before what the socket brought.
    await vi.advanceTimersByTimeAsync(SILENCE_LIMIT_MS);
    expect(connection.connected).toBe(true);
    socket.receive(heartbeat);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(connection.connected).toBe(true);
    expect(FakeSocket.all).toHaveLength(1);
    // It watches on.
    await vi.advanceTimersByTimeAsync(SILENCE_LIMIT_MS);
    expect(connection.connected).toBe(false);
  });

  it('looks at once when the page wakes up', async () => {
    const { connection, socket, wake } = connected();
    sleep(60_000);
    wake();
    await vi.advanceTimersByTimeAsync(500);
    expect(connection.connected).toBe(true);
    socket.receive(heartbeat);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(connection.connected).toBe(true);

    sleep(120_000);
    wake();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(connection.connected).toBe(false);
    await soon();
    expect(FakeSocket.all).toHaveLength(2);
  });

  it('connects anew at once when the browser closed the socket of a frozen tab', async () => {
    const { socket } = connected();
    sleep(60_000);
    socket.drop();
    await soon();
    expect(FakeSocket.all).toHaveLength(2);
  });

  it('leaves a connection alone that was heard just now', async () => {
    const { connection, wake } = connected();
    wake();
    await vi.advanceTimersByTimeAsync(3_000);
    expect(connection.connected).toBe(true);
  });

  it('does not wait for the next check when the network is back', async () => {
    let up = false;
    const { socket, check, wake } = connected(async () => up);
    socket.drop();
    await vi.advanceTimersByTimeAsync(1_100);
    expect(check).toHaveBeenCalledTimes(1);
    up = true;
    wake();
    await soon();
    expect(FakeSocket.all).toHaveLength(2);
  });

  it('drops commands without a connection and shows that there is none', async () => {
    const { connection, socket } = connected();
    connection.send(command);
    expect(socket.sent).toEqual([JSON.stringify(command)]);

    connection.reconnect();
    connection.send(command);
    expect(connection.connected).toBe(false);
    FakeSocket.all[1].open();
    expect(connection.connected).toBe(true);
    expect(FakeSocket.all[1].sent).toEqual([]);
  });
});

describe('Connection after login or logout', () => {
  it('counts as not connected until the new socket opens', () => {
    const connection = new Connection('ws://host/ws', 'control', async () => true);
    FakeSocket.all[0].open();
    expect(connection.connected).toBe(true);
    connection.reconnect();
    expect(connection.connected).toBe(false);
    FakeSocket.all[1].open();
    expect(connection.connected).toBe(true);
  });
});

describe('probeUrl', () => {
  it('asks the API of the service the socket goes to', () => {
    expect(probeUrl('ws://host:8080/ws')).toBe('http://host:8080/api/me');
    expect(probeUrl('wss://host/ws')).toBe('https://host/api/me');
  });
});
