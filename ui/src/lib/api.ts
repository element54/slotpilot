// The JSON HTTP API of the SlotPilot service for logins and users,
// mirroring crates/slotpilot-server/src/api.rs.

import type { MessageKey, Params } from './i18n'

export type Role = 'admin' | 'race_control'

export const roles: readonly Role[] = ['admin', 'race_control']

/** The shortest password the service accepts. */
export const MIN_PASSWORD_CHARS = 8

export interface User {
  id: number
  name: string
  role: Role
}

/** Where this browser stands. */
export type Me =
  /** No user exists yet: create the first administrator. */
  | { state: 'setup' }
  | { state: 'logged_out' }
  | { state: 'logged_in'; user: User }

export type ApiErrorCode =
  | 'bad_request'
  | 'unauthorized'
  | 'forbidden'
  | 'setup_done'
  | 'wrong_credentials'
  | 'too_many_attempts'
  | 'invalid_name'
  | 'password_too_short'
  | 'password_too_long'
  | 'name_taken'
  | 'unknown_user'
  | 'last_admin'
  | 'own_account'
  | 'internal'

const errorCodes: readonly string[] = [
  'bad_request',
  'unauthorized',
  'forbidden',
  'setup_done',
  'wrong_credentials',
  'too_many_attempts',
  'invalid_name',
  'password_too_short',
  'password_too_long',
  'name_taken',
  'unknown_user',
  'last_admin',
  'own_account',
  'internal',
] satisfies ApiErrorCode[]

/** A refused request; `network` if the service could not be reached. */
export class ApiError extends Error {
  readonly code: ApiErrorCode | 'network'
  /** With `too_many_attempts`: seconds until the next try. */
  readonly retryAfterS: number | undefined

  constructor(code: ApiErrorCode | 'network', retryAfterS?: number) {
    super(code)
    this.code = code
    this.retryAfterS = retryAfterS
  }
}

type Fetch = (url: string, init: RequestInit) => Promise<Response>

export class Api {
  #fetch: Fetch

  constructor(fetchFn: Fetch = (url, init) => fetch(url, init)) {
    this.#fetch = fetchFn
  }

  me(): Promise<Me> {
    return this.#request('GET', '/api/me')
  }

  /** Creates the first administrator and logs them in. */
  setup(name: string, password: string): Promise<Me> {
    return this.#request('POST', '/api/setup', { name, password })
  }

  login(name: string, password: string): Promise<Me> {
    return this.#request('POST', '/api/login', { name, password })
  }

  logout(): Promise<void> {
    return this.#request('POST', '/api/logout')
  }

  changePassword(current: string, next: string): Promise<void> {
    return this.#request('PUT', '/api/me/password', {
      current_password: current,
      new_password: next,
    })
  }

  users(): Promise<User[]> {
    return this.#request('GET', '/api/users')
  }

  createUser(name: string, password: string, role: Role): Promise<User> {
    return this.#request('POST', '/api/users', { name, password, role })
  }

  deleteUser(id: number): Promise<void> {
    return this.#request('DELETE', `/api/users/${id}`)
  }

  setRole(id: number, role: Role): Promise<User> {
    return this.#request('PUT', `/api/users/${id}/role`, { role })
  }

  /** Sets another user's password (administrators only); their sessions end. */
  setPassword(id: number, password: string): Promise<void> {
    return this.#request('PUT', `/api/users/${id}/password`, { password })
  }

  async #request<T>(method: string, url: string, body?: unknown): Promise<T> {
    // The session cookie goes along on its own: same origin.
    const init: RequestInit = { method, credentials: 'same-origin' }
    if (body !== undefined) {
      init.headers = { 'Content-Type': 'application/json' }
      init.body = JSON.stringify(body)
    }
    let response: Response
    try {
      response = await this.#fetch(url, init)
    } catch {
      throw new ApiError('network')
    }
    if (response.ok) {
      return (response.status === 204 ? undefined : await response.json()) as T
    }
    const refusal = (await response.json().catch(() => null)) as {
      error?: unknown
      retry_after_s?: unknown
    } | null
    const code = refusal?.error
    const retry = refusal?.retry_after_s
    throw new ApiError(
      typeof code === 'string' && errorCodes.includes(code) ? (code as ApiErrorCode) : 'internal',
      typeof retry === 'number' ? retry : undefined,
    )
  }
}

/** The text that explains a failed request, in the UI language. */
export function apiErrorText(
  error: unknown,
  t: (key: MessageKey, params?: Params) => string,
): string {
  const code = error instanceof ApiError ? error.code : 'internal'
  return t(`api_error.${code}`, {
    seconds: error instanceof ApiError ? (error.retryAfterS ?? 1) : 1,
    min: MIN_PASSWORD_CHARS,
  })
}
