import {
  parseServerMessage,
  type Announcement,
  type ClientMessage,
  type ErrorCode,
  type Replay,
  type Snapshot,
  type Status,
} from './protocol';
import { answerProbe } from './probe';
import { replayMoved } from './replay';

/** How long nothing may come from the service before the connection counts
 * as dead: three of its heartbeats, which come every 2 s whatever else it
 * sends, so one or two held up by the WiFi raise no alarm. */
export const SILENCE_LIMIT_MS = 6_000;
/** When something is overdue: a heartbeat and some jitter. */
const OVERDUE_MS = 3_000;
/** How long an overdue connection has to prove itself once the page wakes
 * up: what came while it slept is handed over in this time. */
const WAKE_LIMIT_MS = 1_000;
/** A timer later than this slept: the tab is in the background, or the
 * computer was asleep. */
const TIMER_LATE_MS = 1_000;
/** How long the check whether the service answers may take. */
const CHECK_LIMIT_MS = 2_000;
/** How long opening a socket may take. */
const OPEN_LIMIT_MS = 3_000;
const RECONNECT_DELAY_MS = 1_000;
const ERROR_SHOWN_MS = 4_000;

/** The code a socket is closed with that had gone silent, for the
 * service's log. */
const CLOSE_SILENT = 4000;

/** Whether the service answers at all; any reply counts, a failed request
 * or a proxy's error (as `pnpm dev` gives while the service is down) not. */
type Reachable = (signal: AbortSignal) => Promise<boolean>;

/** The address that tells whether the service behind `socketUrl` is up. */
export function probeUrl(socketUrl: string): string {
  const url = new URL(socketUrl);
  url.protocol = url.protocol === 'wss:' ? 'https:' : 'http:';
  url.pathname = '/api/me';
  return url.href;
}

function answersAt(url: string): Reachable {
  return async (signal) => {
    try {
      const response = await fetch(url, { cache: 'no-store', signal });
      return response.status < 500;
    } catch {
      return false;
    }
  };
}

/** Calls `listener` whenever the page comes back: shown again, woken up, or
 * the network is back. */
function onPageWake(listener: () => void) {
  if (typeof window === 'undefined') return;
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') listener();
  });
  window.addEventListener('pageshow', listener);
  window.addEventListener('online', listener);
}

/** The live connection to the SlotPilot service; reconnects on its own.
 *
 * A connection can die without the browser hearing of it, e.g. when the
 * WiFi stalls; even with the WiFi back, TCP may wait long before it tries
 * again. So a connection that has gone silent is given up for a new one.
 *
 * After a connection is lost it opens a new socket only once the service
 * answers over HTTP again: browsers such as Firefox wait longer before
 * each new socket to a host whose sockets failed, up to a minute, which
 * would leave a display without data long after the service is back. */
export class Connection {
  snapshot = $state<Snapshot | null>(null);
  /** What changes rarely; the service sends it before the first snapshot
   * of each connection and whenever it changes. */
  status = $state<Status | null>(null);
  /** The saved run replayed: on every display, or (connected with a
   * `query` that asks for one) on this display alone; `null`: none. */
  replay = $state<Replay | null>(null);
  /** Counts the times the replay shown began, ended or jumped
   * (`replayMoved`), changing together with `replay`. */
  replayMoves = $state(0);
  connected = $state(false);
  /** Why the last command was refused, for a few seconds. */
  error = $state<ErrorCode | null>(null);
  /** Counts the commands refused, also for the same reason twice, so a
   * field can show again what the service kept. */
  refusals = $state(0);
  /** Why the service refused the saved result this connection asked to
   * replay: it does not exist (`unknown_result`) or has nothing to play
   * (`nothing_to_replay`). It stays, unlike `error`: asking again would
   * not play it either. */
  refusedReplay = $state<'unknown_result' | 'nothing_to_replay' | null>(null);
  /** Called with the race events that came with the latest snapshot. */
  onannouncements: ((events: Announcement[]) => void) | null = null;
  /** Called with the race events of the replay shown, after the replay
   * moment that shows them. */
  onreplayevents: ((events: Announcement[]) => void) | null = null;
  /** How this page names itself when it answers the service's probes;
   * `null`: it shows no display and does not answer. */
  display: string | null = null;
  /** How this page names itself in the service's log, from the next
   * connection on. */
  page: string;

  #url: string;
  #reachable: Reachable;
  /** What the socket's address asks besides the display's name, as this
   * connection stands when it opens one. */
  #query: (connection: Connection) => string;
  /** Whether the socket's first snapshot is still to come: a replay on
   * every display comes after it, so one kept from before is over. */
  #firstSnapshot = true;
  /** The socket in use; `null` while waiting for the service. */
  #socket: WebSocket | null = null;
  /** Counts the attempts to connect: what belongs to an older one, such as
   * the late events of a socket given up, is ignored. */
  #attempt = 0;
  /** When the service was last heard, on the clock of `performance.now`,
   * which never jumps. */
  #heard = 0;
  /** The one thing waited for: the next message, the socket's opening, the
   * answer of the check, or the time of the next check. */
  #timer: ReturnType<typeof setTimeout> | undefined;
  #check: AbortController | null = null;
  #errorTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    url: string,
    page: string,
    reachable: Reachable = answersAt(probeUrl(url)),
    onWake: (listener: () => void) => void = onPageWake,
    query: (connection: Connection) => string = () => '',
  ) {
    this.#url = url;
    this.#query = query;
    this.page = page;
    this.#reachable = reachable;
    onWake(() => this.#wake());
    this.#connect();
  }

  /** Sends `message`, if connected. Else it is dropped, never kept for
   * later, when e.g. a start would surprise everyone; the page then shows
   * that there is no connection. */
  send(message: ClientMessage) {
    if (this.#socket?.readyState === WebSocket.OPEN) {
      this.#socket.send(JSON.stringify(message));
    } else {
      this.connected = false;
    }
  }

  /** Opens a new connection at once, e.g. after login or logout: the
   * service takes the login from the cookie sent when connecting. */
  reconnect() {
    this.#connect();
  }

  /** Ends whatever attempt is under way and begins another, whose number
   * it returns. The old socket is not waited for: closing a dead one takes
   * as long as the browser likes. Until the next socket opens there is
   * no connection: a command meanwhile would be dropped. */
  #begin(closeCode?: number): number {
    this.connected = false;
    clearTimeout(this.#timer);
    this.#check?.abort();
    this.#check = null;
    const old = this.#socket;
    this.#socket = null;
    const attempt = ++this.#attempt;
    old?.close(closeCode);
    return attempt;
  }

  #connect() {
    const attempt = this.#begin();
    const extra = this.#query(this);
    const socket = new WebSocket(
      `${this.#url}?display=${encodeURIComponent(this.page)}${extra === '' ? '' : `&${extra}`}`,
    );
    this.#firstSnapshot = true;
    this.#socket = socket;
    this.#timer = setTimeout(() => this.#lost(0), OPEN_LIMIT_MS);
    socket.onopen = () => {
      if (attempt !== this.#attempt) return;
      this.connected = true;
      this.#heard = performance.now();
      this.#listen();
    };
    socket.onmessage = (event) => {
      if (attempt !== this.#attempt) return;
      this.#heard = performance.now();
      const message = parseServerMessage(String(event.data));
      if (message?.type === 'status') this.status = message;
      if (message?.type === 'snapshot') {
        if (this.#firstSnapshot && this.replay?.scope === 'all') this.#showReplay(null);
        this.#firstSnapshot = false;
        this.snapshot = message;
      }
      if (message?.type === 'replay') {
        this.#showReplay(message.replay);
        if (message.replay && message.replay.events.length > 0) {
          this.onreplayevents?.(message.replay.events);
        }
      }
      if (message?.type === 'announcements') this.onannouncements?.(message.events);
      if (message?.type === 'error') this.#showError(message.code);
      if (message?.type === 'probe') {
        answerProbe(message.id, this.display, (reply) => this.send(reply));
      }
    };
    socket.onclose = () => {
      if (attempt !== this.#attempt) return;
      // After a silence the page or the network slept (browsers close the
      // sockets of frozen tabs); else the service has just gone down.
      const slept = performance.now() - this.#heard > OVERDUE_MS;
      this.#lost(this.connected && slept ? 0 : RECONNECT_DELAY_MS);
    };
  }

  /** Shows `replay` in place of the one shown, counting its moves. */
  #showReplay(replay: Replay | null) {
    if (replayMoved(this.replay, replay)) this.replayMoves++;
    this.replay = replay;
  }

  /** Gives up the socket, and looks for the service after `delay`. */
  #lost(delay: number) {
    this.connected = false;
    this.#connectWhenUp(delay, CLOSE_SILENT);
  }

  /** Waits until the service has been silent for too long. */
  #listen() {
    clearTimeout(this.#timer);
    const due = this.#heard + SILENCE_LIMIT_MS;
    this.#timer = setTimeout(() => {
      const now = performance.now();
      if (now - this.#heard < SILENCE_LIMIT_MS) this.#listen();
      // The page slept itself: what came meanwhile may not be read yet.
      else if (now - due > TIMER_LATE_MS) this.#demandMessage();
      else this.#lost(0);
    }, due - performance.now());
  }

  /** Gives up the socket unless something comes in a moment. */
  #demandMessage() {
    clearTimeout(this.#timer);
    const heard = this.#heard;
    this.#timer = setTimeout(() => {
      if (this.#heard > heard) this.#listen();
      else this.#lost(0);
    }, WAKE_LIMIT_MS);
  }

  /** The page is back: looks at once how the connection is, as the timers
   * may have slept. */
  #wake() {
    if (this.#socket === null) this.#connectWhenUp(0);
    else if (
      this.#socket.readyState === WebSocket.OPEN &&
      performance.now() - this.#heard > OVERDUE_MS
    ) {
      this.#demandMessage();
    }
  }

  /** Checks after `delay` and then every second whether the service
   * answers, then connects. A check that hangs is given up for another
   * one at once, since it has waited already. */
  #connectWhenUp(delay: number, closeCode?: number) {
    const attempt = this.#begin(closeCode);
    this.#timer = setTimeout(async () => {
      const check = new AbortController();
      this.#check = check;
      this.#timer = setTimeout(() => this.#connectWhenUp(0), CHECK_LIMIT_MS);
      const up = await this.#reachable(check.signal);
      if (attempt !== this.#attempt) return;
      if (up) this.#connect();
      else this.#connectWhenUp(RECONNECT_DELAY_MS);
    }, delay);
  }

  #showError(code: ErrorCode) {
    if (code === 'unknown_result' || code === 'nothing_to_replay') this.refusedReplay = code;
    this.error = code;
    this.refusals += 1;
    clearTimeout(this.#errorTimer);
    this.#errorTimer = setTimeout(() => (this.error = null), ERROR_SHOWN_MS);
  }
}

/** The service's WebSocket address, on the host that served this page. */
export function serviceUrl(location: Location): string {
  const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
  return `${protocol}//${location.host}/ws`;
}
