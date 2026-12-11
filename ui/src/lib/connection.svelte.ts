import {
  parseServerMessage,
  type Announcement,
  type ClientMessage,
  type ErrorCode,
  type Snapshot,
  type Status,
} from './protocol';
import { answerProbe } from './probe';

const RECONNECT_DELAY_MS = 1_000;
const ERROR_SHOWN_MS = 4_000;

/** Whether the service answers at all; any reply counts, a failed request
 * or a proxy's error (as `pnpm dev` gives while the service is down) not. */
export type Reachable = () => Promise<boolean>;

/** The address that tells whether the service behind `socketUrl` is up. */
export function probeUrl(socketUrl: string): string {
  const url = new URL(socketUrl);
  url.protocol = url.protocol === 'wss:' ? 'https:' : 'http:';
  url.pathname = '/api/me';
  return url.href;
}

function answersAt(url: string): Reachable {
  return async () => {
    try {
      const response = await fetch(url, { cache: 'no-store' });
      return response.status < 500;
    } catch {
      return false;
    }
  };
}

/** The live connection to the SlotPilot service; reconnects on its own.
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
  connected = $state(false);
  error = $state<ErrorCode | null>(null);
  /** Called with the race events that came with the latest snapshot. */
  onannouncements: ((events: Announcement[]) => void) | null = null;
  /** How this page names itself when it answers the service's probes;
   * `null`: it shows no display and does not answer. */
  display: string | null = null;

  #url: string;
  #reachable: Reachable;
  #socket: WebSocket | null = null;
  /** Counts the sockets opened, so a pending check for an older one ends. */
  #attempt = 0;
  #errorTimer: ReturnType<typeof setTimeout> | undefined;

  constructor(url: string, reachable: Reachable = answersAt(probeUrl(url))) {
    this.#url = url;
    this.#reachable = reachable;
    this.#connect();
  }

  send(message: ClientMessage) {
    if (this.#socket?.readyState === WebSocket.OPEN) {
      this.#socket.send(JSON.stringify(message));
    }
  }

  /** Opens a new connection at once, e.g. after login or logout: the
   * service takes the login from the cookie sent when connecting. */
  reconnect() {
    const old = this.#socket;
    if (old) {
      old.onclose = null;
      old.close();
    }
    this.#connect();
  }

  #connect() {
    const socket = new WebSocket(this.#url);
    const attempt = ++this.#attempt;
    this.#socket = socket;
    socket.onopen = () => (this.connected = true);
    socket.onmessage = (event) => {
      const message = parseServerMessage(String(event.data));
      if (message?.type === 'status') this.status = message;
      if (message?.type === 'snapshot') this.snapshot = message;
      if (message?.type === 'announcements') this.onannouncements?.(message.events);
      if (message?.type === 'error') this.#showError(message.code);
      if (message?.type === 'probe') {
        answerProbe(message.id, this.display, (reply) => this.send(reply));
      }
    };
    socket.onclose = () => {
      this.connected = false;
      this.#connectWhenUp(attempt);
    };
  }

  /** Checks every second whether the service answers, then connects;
   * stops if another socket was opened meanwhile. */
  #connectWhenUp(attempt: number) {
    setTimeout(async () => {
      if (attempt !== this.#attempt) return;
      const up = await this.#reachable();
      if (attempt !== this.#attempt) return;
      if (up) this.#connect();
      else this.#connectWhenUp(attempt);
    }, RECONNECT_DELAY_MS);
  }

  #showError(code: ErrorCode) {
    this.error = code;
    clearTimeout(this.#errorTimer);
    this.#errorTimer = setTimeout(() => (this.error = null), ERROR_SHOWN_MS);
  }
}

/** The service's WebSocket address, on the host that served this page. */
export function serviceUrl(location: Location): string {
  const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
  return `${protocol}//${location.host}/ws`;
}
