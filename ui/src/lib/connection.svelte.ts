import {
  parseServerMessage,
  type Announcement,
  type ClientMessage,
  type ErrorCode,
  type Snapshot,
} from './protocol'
import { answerProbe } from './probe'

const RECONNECT_DELAY_MS = 1_000
const ERROR_SHOWN_MS = 4_000

/** The live connection to the SlotPilot service; reconnects on its own. */
export class Connection {
  snapshot = $state<Snapshot | null>(null)
  connected = $state(false)
  error = $state<ErrorCode | null>(null)
  /** Called with the race events that came with the latest snapshot. */
  onannouncements: ((events: Announcement[]) => void) | null = null
  /** How this page names itself when it answers the service's probes;
   * `null`: it shows no display and does not answer. */
  display: string | null = null

  #url: string
  #socket: WebSocket | null = null
  #errorTimer: ReturnType<typeof setTimeout> | undefined

  constructor(url: string) {
    this.#url = url
    this.#connect()
  }

  send(message: ClientMessage) {
    if (this.#socket?.readyState === WebSocket.OPEN) {
      this.#socket.send(JSON.stringify(message))
    }
  }

  /** Opens a new connection at once, e.g. after login or logout: the
   * service takes the login from the cookie sent when connecting. */
  reconnect() {
    const old = this.#socket
    if (old) {
      old.onclose = null
      old.close()
    }
    this.#connect()
  }

  #connect() {
    const socket = new WebSocket(this.#url)
    this.#socket = socket
    socket.onopen = () => (this.connected = true)
    socket.onmessage = (event) => {
      const message = parseServerMessage(String(event.data))
      if (message?.type === 'snapshot') this.snapshot = message
      if (message?.type === 'announcements') this.onannouncements?.(message.events)
      if (message?.type === 'error') this.#showError(message.code)
      if (message?.type === 'probe') {
        answerProbe(message.id, this.display, (reply) => this.send(reply))
      }
    }
    socket.onclose = () => {
      this.connected = false
      setTimeout(() => this.#connect(), RECONNECT_DELAY_MS)
    }
  }

  #showError(code: ErrorCode) {
    this.error = code
    clearTimeout(this.#errorTimer)
    this.#errorTimer = setTimeout(() => (this.error = null), ERROR_SHOWN_MS)
  }
}

/** The service's WebSocket address, on the host that served this page. */
export function serviceUrl(location: Location): string {
  const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:'
  return `${protocol}//${location.host}/ws`
}
